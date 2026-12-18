# Stage 3 (revised) — Model acquisition via `fila model`, frozen JSON contracts, hardening

> **Note (2026-12-18, storage-layout unification):** the cache locations described below are
> superseded — model weights now cache in `~/.cache/huggingface` (`FILAMENT_MODEL_CACHE` to
> override, `HF_HOME` still wins), and filament state moved to `~/.config/fila` /
> `$FILAMENT_HOME`. Legacy `.fastembed_cache` / `~/.demongrep` paths mentioned here are
> historical. See `filament-storage-layout.md`.

Supersedes the Stage 3 section of `filament-unification-plan.md` (2026-12-18). The original
Stage 3 ("Hardening & docs", steps 3.1–3.5) is re-cut around a new direction:

**Model download becomes an explicit, user-initiated step (`fila model`), never a side effect of
`index`/`search`/tests.** Tests and JSON output change accordingly.

## Why diverge

The original 3.3 offered "document pre-download *or* gate tests behind a feature flag" as
alternatives. Neither is enough:

- fastembed downloads weights lazily on first `TextEmbedding::try_new`
  (`dgrep/src/embed/embedder.rs:269` → fastembed `InitOptions`), into `./.fastembed_cache` in the
  **current working directory** unless `FASTEMBED_CACHE_DIR` is set
  (fastembed 5.17.4, `common.rs:12-16`). So today, `fila index`/`fila search` — and the `ml`-gated
  tests — can silently drop a cache directory into whatever repo the command ran in, or block for
  minutes on a multi-hundred-MB download mid-search.
- dgrep's own `setup` command is a stub (`dgrep/src/cli/setup.rs`: a `println!` and a TODO); there
  is no real download path anywhere in `fila`.
- The `ml` test gate (`fila-cli/Cargo.toml` `[features] ml`) gates on a flag but not on model
  presence, so an `ml` run still triggers an implicit download — exactly what this stage removes.

Making acquisition explicit fixes all three: the process is visible to the user, cache location is
deterministic, and index/search/tests can be hardened to *fail fast* instead of downloading.

## Facts established from the codebase (survey, 2026-12-18)

- Cache resolution is fastembed-internal: `FASTEMBED_CACHE_DIR` env var, else `HF_HOME`
  (higher precedence), else `./.fastembed_cache`. Neither dgrep nor fila-cli sets any of them.
- `ModelType` (16 models, short names, dims, quantization) lives in
  `dgrep/src/embed/embedder.rs:8-245`; `from_str`/`name`/`short_name`/`all`/`dimensions`/
  `is_quantized` are all public. fila-cli already wraps it in `ModelChoice::resolve`
  (`fila-cli/src/demongrep.rs:27-45`).
- Model *use* sites in fila-cli: `EmbeddingService::with_model` in `index`
  (`demongrep.rs:210`), `search` (`demongrep.rs:406`), `sync_store` (`demongrep.rs:564`). All go
  through dgrep; dgrep stays untouched (Stage 1 deviation rule).
- fastembed honors `HF_HUB_OFFLINE=1` (via hf-hub): with it set, a cache miss is a **load error,
  not a download**. This is the enforcement mechanism for "no downloads during index/search".
- `global_store_path` / `create_global_store` (`fila-cli/src/demongrep.rs:299-319`) and dgrep's
  config (`dgrep/src/config/mod.rs:92-95`) write under `~/.demongrep` — the Stage 3.2 isolation
  target.
- Current JSON emitters (all in `fila-cli/src/render.rs`): `search_json` (local `SearchResultJson`
  DTO), `index_json` (serializes `IndexProducts`), `report_json`
  (`{summary, index|null}`), `expanded_search_json` (`{query, results}`), `trace_json`
  (serializes `TraceProducts`). None carries a schema version; none is pinned by a test.
- fastembed 5.17.4 is already in the lockfile via dgrep; a direct fila-cli dep on it adds no
  compile weight.

---

## Revised steps

### 3.1 — Freeze the JSON output schema with contract tests, and version it

| #   | Step                                                                                                                                       | %   | Reference                                                                                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------ | --- | ---------------------------------------------------------------------------------------------------------------------------- |
| 3.1a | Add `schema_version: 1` as the first field of every `fila … --format json` document (search, expanded-search, index, report, trace, model) | 100% | `fila-cli/src/render.rs` (all `*_json` fns)                                                                                   |
| 3.1b | Split each `render::*_json` into a pure core that builds a `serde_json::Value` + a thin stdout writer, so contract tests need no subprocess | 100% | `fila-cli/src/render.rs`; data-layer rule (no printing) unchanged                                                             |
| 3.1c | New hermetic contract tests pinning the **exact top-level and per-object key sets** (fail on missing *and* unknown keys) for every JSON doc: search, expanded-search, index, report (both `index` shapes), trace, model list, model download | 80%  | `fila-cli/tests/contract.rs` (new); fixtures from `brahm/fixtures/`, fake `SearchProducts`/`IndexProducts`, no DB, no model   |
| 3.1d | Contract tests also assert invariants the scripts rely on: one document per invocation, `results` sorted by score desc, `index: null` when no DB | 100% | same file                                                                                                                    |

3.1 execution notes (2026-12-18):

- Model list/download documents land with 3.3 (`model.rs` does not exist yet); their contract
  tests are added then. All five currently existing documents are pinned (12 tests, green).
- "First field" required `serde_json`'s `preserve_order` feature (default `BTreeMap` sorts keys
  alphabetically). Added to fila-cli only; dgrep/brahm manifests untouched. dgrep reads
  `metadata.json` via `Value::get` only, so key order there is unaffected.
- Optional fields that are `skip_serializing_if = None` are *absent*, not `null` (search result
  `signature`/`context_*`, `summary.architecture`); the contract pins both shapes explicitly.
  `timing: null` and report `index: null` *are* emitted as null.

The search shape stays `{schema_version, query, results[{path, start_line, end_line, kind, content,
score, signature?, context_prev?, context_next?}], timing?}` — mirroring demongrep's
`JsonOutput` (`dgrep/src/search/mod.rs:17-48`) is still the contract; versioning it is the change.

### 3.2 — Hermetic test isolation

| #   | Step                                                                                                                                       | %   | Reference                                                                                     |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------ | --- | ----------------------------------------------------------------------------------------------- |
| 3.2a | Test helper sets `FASTEMBED_CACHE_DIR` and `FILAMENT_HOME` (new env override, see 3.3c) before any dgrep/fila-cli call; no test may rely on `~/.demongrep` or a repo-local `.fastembed_cache` | 100% | `fila-cli/tests/hermetic/mod.rs` (shared helper module)                                          |
| 3.2b | `.demongrep.db` always under a `tempfile::TempDir` fixture repo; a test-wide guard asserts `~/.demongrep` is untouched (mtime/snapshot)   | 100% | `fila-cli/tests/library.rs` (`mod ml`); `fila-cli/src/demongrep.rs` (global store)               |
| 3.2c | `fila-cli`'s `global_store_path`/`create_global_store` honor `FILAMENT_HOME` as the `~/.demongrep` root when set (dgrep's own config path is out of scope — fila-cli never calls the global path unless asked) | 100% | `fila-cli/src/demongrep.rs`                                                                      |

3.2 execution notes (2026-12-18):

- Helper is `fila-cli/tests/hermetic/mod.rs`, `mod`-included by all three test binaries.
  `isolate()` returns a guard holding one global mutex (env vars are process-global;
  `std::sync::Mutex` is not reentrant, so helpers like `joined()` must NOT isolate —
  every test holds exactly one guard). It sets `HOME` to a process-wide fake dir
  (never restored), and `FILAMENT_HOME`/`FASTEMBED_CACHE_DIR` to per-test temp dirs.
  The guard's `Drop` snapshots the real `~/.demongrep` (path+mtime, captured once
  before the first env mutation) and fails the test on any change.
- `$HOME` redirection is load-bearing: dgrep's `get_search_db_paths` hardcodes
  `dirs::home_dir()` for its global-store lookup, and dgrep stays untouched.
- Same caveat for dgrep's own `get_index_db_path` (`index` command): tests must only
  use fila-cli's index, which honors `FILAMENT_HOME` (recorded in the helper docs).
- `global_store_path`/`create_global_store` now resolve through a `state_root()`
  helper: `$FILAMENT_HOME` when set and non-empty, else `~/.demongrep`.
- `ml` tests additionally assert the store lives in the fixture TempDir and that
  weights populate `FASTEMBED_CACHE_DIR` with no repo-local `.fastembed_cache`.

### 3.3 — `fila model`: explicit model choice and pre-download (replaces old 3.3)

New subcommand + new module `fila-cli/src/model.rs`. dgrep untouched; fila-cli gains a direct
`fastembed = "5"` dep (already in the lockfile — zero added compile weight) because the download
and cache-presence checks must bypass dgrep's `FastEmbedder` (which prints and always loads).

| #   | Step                                                                                                                                                                                                                                       | %   | Reference                                                                                                        |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --- | ---------------------------------------------------------------------------------------------------------------- |
| 3.3a | `fila model` / `fila model list`: table of all 16 models — short name, HF name, dims, quantized, cached status; `--format json` emits `{schema_version, cache_dir, offline, models:[{name, repo, dimensions, quantized, cached}]}`         | 0%  | `model.rs` (new); data from `ModelType::all()` (`dgrep/src/embed/embedder.rs:194-211`)                            |
| 3.3b | `fila model download [name]` (default: `ModelType::default()` = `minilm-l6-q`): sets `FASTEMBED_CACHE_DIR` to the filament cache, clears `HF_HUB_OFFLINE` for this process only, constructs `TextEmbedding::try_new` with download progress — that single constructor call *is* the download; then verifies the cache entry and prints `{schema_version, model, cache_dir, bytes}`. Unknown names: hard error listing valid short names (reuse `ModelChoice::resolve`'s pattern) | 0%  | `model.rs`; `demongrep.rs:33-45`                                                                                   |
| 3.3c | Deterministic cache location: filament cache dir = `$FILAMENT_HOME/models` if set, else `~/.demongrep/models` (same root as the global store — one place to point at, wipe, or bind-mount in CI). `fila`'s main sets `FASTEMBED_CACHE_DIR` to it before any command runs | 0%  | `main.rs`; consistent with `demongrep.rs:304` and `dgrep/src/config/mod.rs:95`                                    |
| 3.3d | **Offline enforcement:** `fila index`/`search`/`trace` set `HF_HUB_OFFLINE=1` for the process before loading any model, so a cache miss fails immediately with "model 'X' not downloaded; run `fila model download X`" instead of downloading. `model download` is the only path that may go online | 0%  | `main.rs` (env set in `run()`); error mapping at the `EmbeddingService::with_model` call sites (`demongrep.rs:210,406,564`) |
| 3.3e | `fila model path`: prints the cache dir (for scripts and CI)                                                                                                                                                                                 | 0%  | `model.rs`                                                                                                         |
| 3.3f | CLI surface revision recorded here (per the 2026-12-18 `report` precedent): `model` joins `search`/`index`/`report`/`trace`; `search/index --model` remain name resolvers, and a search/index on an undownloaded model is now an error, not a download | 0%  | `main.rs` (`Command::Model`), root `README.md` usage block                                                         |

Design notes / decisions:

- **Why `HF_HUB_OFFLINE` rather than a hand-rolled "is it cached?" file check:** fastembed exposes
  no cache-presence API and its on-disk layout is internal; a file heuristic would be a heuristic.
  The offline flag is fastembed/hf-hub's own guarantee and makes the property static: after
  `fila model download`, every subsequent fila process is structurally incapable of downloading.
  Cache *listing* (`cached` status in 3.3a) may use a directory-existence heuristic — it is
  display-only and never gates execution.
- **Why not touch dgrep:** same rule as Stage 1 — dgrep stays byte-identical; its stub `setup`
  command is left alone (Open question 4 already covers whether the dgrep binary survives; the
  stub download TODO there is now superseded by `fila model`).
- **Reranker models:** `--rerank` uses dgrep's `NeuralReranker` (`fila-cli/src/demongrep.rs`),
  which loads its own ONNX model. Survey its load path during execution; if it also downloads
  lazily, extend `fila model` to cover it or set the same offline guard (record outcome here).

### 3.4 — Tests re-gated on explicit model state (old 3.3's feature-flag idea, now enforced)

| #   | Step                                                                                                                                     | %   | Reference                                             |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------- | --- | ------------------------------------------------------- |
| 3.4a | `ml` feature stays, but its tests no longer download: the test harness calls the `model.rs` download helper once per run against a shared cache (opt-in via `FILAMENT_TEST_CACHE`), then runs everything with `HF_HUB_OFFLINE=1` | 0%  | `fila-cli/tests/library.rs` `mod ml`; new test helper    |
| 3.4b | A test asserts the offline guard itself: with an empty cache, `index`/`search` fail with the "run `fila model download`" error and the cache dir stays empty (proves no implicit download) | 0%  | `contract.rs` or `library.rs`                            |
| 3.4c | Hermetic (no-`ml`) suite unchanged at green: brahm + contract tests need no weights and no network                                                            | 0%  | `cargo test -p fila-cli`                                 |

### 3.5 — Update root `README.md`

| #   | Step                                                                                                                                     | %   | Reference      |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------- | --- | ---------------- |
| 3.5a | Usage block gains `model`; the dangling "Download the embedding model" line becomes `fila model download minilm-l6-q` (or `--model` of choice); document `FASTEMBED_CACHE_DIR`/`FILAMENT_HOME` and the offline behavior | 0%  | `README.md`      |
| 3.5b | JSON contract pointer: `fila-cli/tests/contract.rs` is the pinned schema; note `schema_version` on every document                       | 0%  | `README.md`      |

### 3.6 — Full-workspace verification (old 3.5)

| #   | Step                                                                                                                                     | %   | Reference |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------- | --- | --------- |
| 3.6a | `cargo test --workspace` green from repo root (unsandboxed, for the LMDB/`ipc-sysv-sem` tests blocked in the dev sandbox — also closes Stage 0.4/1/2 caveats) | 0%  | n/a       |
| 3.6b | `cargo clippy --workspace --all-targets` clean; `cargo build --workspace` green                                                          | 0%  | n/a       |
| 3.6c | Clean-clone build (fresh target dir) works per README instructions                                                                       | 0%  | n/a       |

---

## Verifiable complete state

Stage 3 is complete when **all** of the following hold, from a clean clone of the repo root:

1. **Explicit acquisition, nothing implicit.**
   - `fila model list --format json` emits one document with `schema_version`, `cache_dir`, and all
     16 models with `cached` status — and downloads nothing (assert: cache dir does not exist
     before, still doesn't after).
   - `fila model download bge-small --format json` creates exactly one entry under
     `$FILAMENT_HOME/models` (or `~/.demongrep/models`) and reports its size; running it again is a
     no-op hit against the cache.
   - With an empty cache, `fila index <fixture>` and `fila search "q" --path <fixture>` both fail
     with an error naming the model and `fila model download`, and the cache directory remains
     empty (offline guard proven — this is test 3.4b, not just a manual check).
2. **No downloads during index/search/tests.** With the model downloaded, `fila index`,
   `fila search`, `fila search --expand`, and `fila trace` on a fixture run fully offline
   (`HF_HUB_OFFLINE` in effect); `cargo test --workspace` (unsandboxed, including `ml`-gated tests
   pointed at a prepared cache via `FILAMENT_TEST_CACHE`) passes with zero network fetches, no
   `.fastembed_cache` directory created in any fixture repo, and `~/.demongrep` untouched by tests.
3. **Frozen JSON.** Every `--format json` document starts with `"schema_version": 1`;
   `cargo test -p fila-cli --test contract` pins the exact key sets of all seven documents and
   fails on any added or removed key.
4. **Workspace green.** `cargo test --workspace` and `cargo clippy --workspace --all-targets` pass
   from the repo root; `cargo build --workspace` green; dgrep and brahm crates otherwise
   byte-identical to their Stage 2 state (the only fila-side changes are `main.rs`, `render.rs`,
   `demongrep.rs` global-path env override, new `model.rs`, new tests, README).
5. **Docs.** README usage lists `model`; the setup section's model step is `fila model download`;
   cache-location and offline behavior are documented.

## Open questions carried into execution

1. Neural reranker (`--rerank`) model loading: confirm whether it shares the fastembed cache or
   downloads separately; extend `fila model` coverage or the offline guard accordingly (3.3 note).
2. `schema_version` bump policy: document that any key-set change requires a bump — contract
   tests are the enforcement, but the rule belongs in the README contract pointer (3.5b).
3. Whether `fila model download` with no argument should download *only* the default
   (`minilm-l6-q`, chosen) or offer an interactive picker — plan assumes default-only; interactive
   selection is out of CLI scope.
4. Old Open question 4 (publish brahm/dgrep binaries alongside `fila`) now also subsumes dgrep's
   stub `setup` command: if the dgrep binary survives, its `setup` should either delegate or be
   removed in favor of `fila model`.

_This is the planning phase. No code will be changed until explicitly commanded._