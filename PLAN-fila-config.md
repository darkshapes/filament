# Filament `fila config` Plan

Goal: a `fila config` command group for managing filament configuration,
starting with a per-repo `fila.toml` that is **no longer brahm-only** — it
also carries dgrep's embedding-critical settings (`model`, `enrich`) so
embeddings cannot break unexpectedly from per-invocation flag drift.

Depends on: `PLAN-cli-consolidation.md` Stage 2 (which relocates the
`execute_init` logic into the brahm lib, CLI-free, ready for `fila config
init` to call).

State: **planning only — no code changed.** Do not execute without explicit command.

---

## Design decisions (settled)

- **No standalone `init` verb in fila-cli.** Config scaffolding lives under
  `fila config init`. `init` was misleading — no config file is a
  prerequisite for `index`/`report`.
- **Config file is `fila.toml`, project-wide.** Not `brahm.toml`. No
  legacy fallback: `brahm.toml` is dropped outright (pre-1.0; a fallback
  would leave dead-end code and comments for no benefit).
- **`model` and `enrich` migrate into `fila.toml`.** These change what gets
  embedded; a per-invocation flag that silently diverges between index runs
  corrupts the index. Config-file pinning makes the setting a recorded,
  repo-owned decision.
- **Precedence: CLI flag > `fila.toml` > built-in default**, resolved at the
  fila-cli boundary. dgrep and brahm libs stay flag/API-driven; fila-cli
  fills `IndexRequest`/`SearchRequest`/`ScanRequest` from the merged config.
- **Hand-editing TOML is the interface for now.** No `config set`. Acceptable
  until the final steps of this plan, where a better editing affordance may
  replace it.
- **Cache directories are out of scope.** They stay env-var-driven
  (`$FILAMENT_HOME`, `$FILAMENT_MODEL_CACHE`; `dgrep/src/paths.rs:31,50`).
  A future user-tier config (`$FILAMENT_HOME/config.toml`) may live under the
  same command group, but is a separate concern from repo config.

## Flag classification (what migrates, what stays per-invocation)

Dividing line: settings that change **what gets embedded/indexed** or
**retrieval behavior** → config; settings that change **this run's output**
→ stay flags.

Migrate to `fila.toml`:

| Key | Current flag | Rationale |
|-----|--------------|-----------|
| `index.model` | `fila index --model` / `fila search --model` | Model choice must match between index and search; pinning in the repo prevents drift |
| `index.enrich` | `fila index --enrich` | Changes embeddings; toggling silently requires re-index — must be recorded, not per-run |
| `search.max_results` | `fila search -m` | Sensible per-project default (monorepos want more) |
| `search.rerank` / `search.rerank_top` | `fila search --rerank/--rerank-top` | Quality/speed tradeoff tuned once per project |
| `search.rrf_k` | `fila search --rrf-k` | Retrieval tuning, stable per project |
| `search.vector_only` | `fila search --vector-only` | Retrieval mode, stable per project |

Stay per-invocation flags (presentation/transient):
`--format`, `--content`, `--scores`, `--compact`, `--per-file`,
`--filter-path`, `--dry-run`, `--path`, `--sync`, `--global`, `--no-index`,
`--output`, `--exclude`*, `--no-hash`, `--follow-symlinks`, `--config`.

\* `--exclude` remains a flag but its value **appends** to `scanner.exclude`
from `fila.toml` (existing merge behavior, `fila-cli/src/brahm.rs:114`).

---

## Stage 1 — Rename `brahm.toml` → `fila.toml` (clean break)

| # | Step | % | Lines |
|---|------|---|-------|
| 1.1 | Rename the config filename constant(s); update discovery paths | 100% | `brahm/src/config/mod.rs` (`init_default`, `find_or_default`) |
| 1.2 | Update `.bak` fallback filename | 100% | `brahm/src/config/mod.rs` (`backup_and_save`) |
| 1.3 | Update doc comments and `--config` help text referencing `brahm.toml` | 100% | `brahm/src/config/mod.rs`, `fila-cli/src/main.rs`, `fila-cli/src/brahm.rs` |
| 1.4 | Update tests asserting the filename | 100% | `brahm/src/config` tests (`test_init_default_creates_file`) |
| 1.5 | Bump `schema_version` `"2.0"` → `"3.0"` (breaking change marker) | 100% | `brahm/src/config/mod.rs` (`default_config_schema_version`) |

- [x] **Stage 1 complete**
- Verifiable state: `cargo test --workspace` passes (except the 6 known
  sandbox failures); `grep -rn "brahm.toml" --include="*.rs"` returns nothing
  outside CHANGELOGs/reports; `cargo clippy --workspace --all-targets` clean.

Stage 1 notes:

- The filename was a string literal in four places (`init_default` ×2,
  `find_or_default` ×2, `backup_and_save` fallback) rather than a named
  constant; all four were renamed to `fila.toml`. A shared constant may be
  worthwhile when Stage 2 generalizes the type.
- Step 1.4's `brahm/src/cli/handlers.rs` tests no longer exist (moved to
  `brahm::config::init_default` in consolidation Stage 2.1); the filename
  assertion lives in `brahm/src/config/mod.rs` tests and was updated there.
- No `schema_version` assertions existed in tests (the `"2.0"` hits in
  `milestone06`/`milestone07` tests are report/architecture schema versions,
  unrelated to config). `SCHEMA_VERSION` in `fila-cli/src/render.rs` is the
  output-document version, not the config version — untouched.
- Only remaining `brahm.toml` mentions in the repo are in this plan and
  `brahm/reports/` (historical validation report) — both exempt per the
  verifiable-state criteria. READMEs needed no changes.
- Verified: `cargo fmt --check` clean; `cargo clippy --workspace --all-targets`
  clean (except the pre-existing dgrep `global_store_migration`
  `needless_borrow` warning); `cargo test --workspace` 256 passed / 6 failed —
  the 6 are exactly the known dgrep `vectordb::store` LMDB sandbox failures;
  `cargo test -p brahm -p fila-cli -p fila-hash` fully green.

## Stage 2 — Generalize the config type into a project config

`BrahmConfig` becomes the project-wide `fila.toml` schema. Keep brahm's
scanner fields where they are; add dgrep sections.

| # | Step | % | Lines |
|---|------|---|-------|
| 2.1 | Rename `BrahmConfig` → `FilaConfig` (or add a new `FilaConfig` in a neutral location — decide at implementation; brahm's `config` module is an awkward home for dgrep keys) | 100% | new `fila-cli/src/config.rs` |
| 2.2 | Add `#[serde(default)]` sections: `[index]` (`model: Option<String>`, `enrich: bool`) and `[search]` (`max_results`, `rerank`, `rerank_top`, `rrf_k`, `vector_only`) — every field defaulted so absent sections are valid | 100% | `fila-cli/src/config.rs` |
| 2.3 | Keep `BrahmConfig` as a re-export or move scanner fields under `[scanner]` in the new type (existing layout already nests them) | 100% | `fila-cli/src/config.rs` re-exports `brahm::config` |
| 2.4 | Validation: reject unknown keys (`deny_unknown_fields`) so typos in `fila.toml` fail loudly instead of silently using defaults | 100% | `fila-cli/src/config.rs`, `brahm/src/config/mod.rs` |
| 2.5 | Unit tests: parse a full `fila.toml` with all sections; parse a minimal file (scanner only); reject unknown key | 100% | `fila-cli/src/config.rs` tests (14) |

- [x] **Stage 2 complete**
- Verifiable state: `cargo test` passes; a hand-written `fila.toml` with
  `[index] model = "..."` round-trips through load → `config show` → save.

Stage 2 notes:

- **Direction decision (2.1):** the reverse of the sketch — a new
  `FilaConfig` in neutral `fila-cli::config`, with `BrahmConfig` kept
  unchanged in `brahm::config` as the scanner-section type. Moving the type
  into brahm and re-exporting from fila-cli is impossible: fila-cli already
  depends on brahm, so brahm cannot depend back (cargo rejects the cycle —
  hit and confirmed). `FilaConfig::to_brahm()` bridges the two;
  `FilaConfig` re-exports `BrahmConfig`/`ScannerConfig`/`ExclusionConfig`
  from brahm for consumers.
- **Duplication accepted:** `init_default`, `find_or_default`,
  `save_to_path`, and `backup_and_save` exist on both types (different
  schemas, different crates — no shared trait without a new crate).
  Brahm's copies are documented as scanner-only scaffolding; the plan's
  Stage 3 `config init` will use the `fila_cli::config` one.
- **Defaults (2.2):** `[search]` defaults mirror today's CLI flag defaults
  (`max_results` 25, `rrf_k` 20.0, `rerank_top` 50, rerank/vector_only
  off); `[index]` defaults to `model = None` (built-in default) and
  `enrich = false`.
- **`deny_unknown_fields` (2.4):** applied to `FilaConfig`, `IndexConfig`,
  `SearchConfig`, and retroactively to brahm's `BrahmConfig`/`ScannerConfig`/
  `ExclusionConfig` so both parsers fail loudly on typos. `BrahmConfig`'s
  `deny_unknown_fields` is technically a Stage-1-era concern (a `2.0`-era
  file with extra keys now errors instead of loading) — consistent with the
  no-fallback decision.
- **`analyze` now loads the full schema:** an explicit `--config` path is
  parsed as `FilaConfig` (so a complete `fila.toml` with `[index]`/`[search]`
  sections is accepted, and typos fail loudly); discovery still tolerates a
  missing/invalid file and falls back to defaults (pre-existing lenient
  behavior). `AnalysisProducts.config` remains `BrahmConfig` (via
  `to_brahm()`) — switching it is a Stage 3 concern for `config show`.
- **`toml = "0.8"`** added to fila-cli's deps (same version brahm uses; the
  workspace table has no `toml` entry, so the member-local declaration
  matches the consolidation plan's rules).
- Verified: `cargo fmt --check` and `cargo clippy --workspace --all-targets`
  clean (except the pre-existing dgrep `global_store_migration` warning);
  `cargo test --workspace` 271 passed / 6 failed (the known dgrep
  `vectordb::store` LMDB sandbox failures); a hand-written `fila.toml` with
  all three sections loads through `fila report --config` end-to-end, and a
  typo'd key (`modle`) fails with a pointing error. The load → save
  round-trip is covered by unit tests (`save_roundtrip`,
  `init_default_writes_parsable_config`); the `config show` leg of the
  verifiable state lands with Stage 3.

## Stage 3 — `fila config` command group in fila-cli

| # | Step | % | Lines |
|---|------|---|-------|
| 3.1 | Add `Config(ConfigArgs)` variant to `Command` with `init` / `show` subcommands | 100% | `fila-cli/src/main.rs` |
| 3.2 | `config init`: call the lib-side init function from consolidation Stage 2.1, targeting `fila.toml`; keep exists/`--force` guard; support `--path` and `--force` | 100% | `fila-cli/src/main.rs` (`run_config`) |
| 3.3 | `config show [--path <repo>]`: print the effective merged config (defaults + `fila.toml` + relevant flags) with per-key source annotation (`default` / `fila.toml` / `flag`); `--format json` emits one machine-readable document | 100% | `fila-cli/src/main.rs`, `fila-cli/src/render.rs` |
| 3.4 | `config show` never writes files; `init` is the only writing action | 100% | — |

- [x] **Stage 3 complete**
- Verifiable state: `fila config init` in a temp dir creates `fila.toml`;
  second run without `--force` fails; `fila config show` lists every key with
  its source; `fila config show --format json` is valid single-document JSON.

Stage 3 notes:

- **`config init` uses `fila_cli::config::init_default`** (the Stage-2
  full-schema version), not brahm's scanner-only `init_default` — so the
  generated file carries `[scanner]`, `[index]`, and `[search]` sections.
  `init` takes the repository as a positional arg (default `.`) plus
  `--force`; the exists-guard error message names `--force`.
- **`config show` source annotation is `default` / `config` / `env`** (the
  plan's three-tier `default` / `fila.toml` / `flag`, with the flag tier
  resolved as *environmental* flags per user direction): precedence is
  environment > `fila.toml` > built-in default. `EnvSources`
  (`fila-cli/src/config.rs`) snapshots the tracked env vars
  (`FILAMENT_HOME`, `FILAMENT_MODEL_CACHE`, `HF_HOME`, `HF_HUB_OFFLINE`,
  `DEMONGREP_BATCH_SIZE`, `FASTEMBED_CACHE_DIR`, `RUST_LOG`) plus the
  resolved `state_root`/`model_cache` (cache dirs are env-var-driven by
  design, out of `fila.toml` scope — reported here so `show` reflects the
  whole effective configuration). When any tracked var is set, every leaf
  source is `env`. JSON shape: every leaf key is `{"value": …, "source":
  …}`; top level is `config_file` (null when no file),
  `config_schema_version`, `scanner`, `index`, `search`, `env`. Nested
  sections are plain objects — the document's own `schema_version` (render
  contract, first key) is inserted once at the top only.
- **Discovery is now strict where it matters.** New
  `FilaConfig::find_or_error` (repo path only — the cwd fallback from
  `find_or_default` was dropped: discovery from a repo root is the correct
  semantics, and the cwd fallback could pick up an unrelated file) is used
  by `config show` and `analyze`. A `fila.toml` that fails the full schema
  falls back to a scanner-only parse (legacy `BrahmConfig`-shaped file:
  bare scanner keys, no `schema_version`) with a stderr warning; a file
  that fails both, or that carries `schema_version` but fails the full
  parse, is a hard error. `find_or_default` remains for lenient callers.
- **Schema-version mismatch warns, not errors**: a file with
  `schema_version = "2.0"` parses (the field is a plain string) but logs a
  stderr warning pointing at `fila config init --force`.
- **`BrahmConfig::load_scanner_only`** (new, brahm) parses a file *as* a
  `ScannerConfig` (bare keys) and rejects files carrying `schema_version` —
  used by the fallback above. A new `BrahmError::TomlDeserializationMessage`
  variant carries the path-annotated parse error.
- **Contract tests** (`fila-cli/tests/contract.rs`): `config show` document
  pins the exact key set (top level, every leaf's `value`+`source`,
  exclusions sub-objects) and joins the single-line-document test.
- Verified end-to-end with the built binary: `config init` creates
  `fila.toml` / second run without `--force` exits 1 / `--force` succeeds;
  `config show` text lists every key with source; `--format json` is valid
  single-document JSON; `report` loads a full-schema `fila.toml` and fails
  loudly on a typo'd key. With a tracked env var set (e.g.
  `FILAMENT_HOME`), every leaf source flips to `env` and the `[env]`
  section lists the vars + resolved cache dirs. fmt/clippy clean;
  `cargo test --workspace` 281 passed / 6 failed (the known dgrep LMDB
  sandbox failures).

Follow-up (user-requested): the env-source end-to-end behavior is now a
test, not just a manual check — `fila-cli/tests/library.rs`:
`config_show_end_to_end_all_defaults_without_env` (no fila.toml, no env →
every leaf reads `default`, `env.active` false) and
`config_show_end_to_end_env_var_flips_sources` (`FILAMENT_HOME` set → every
leaf reads `env`, `state_root` resolves to it). Both run against the real
`EnvSources::from_environment()` with all tracked vars cleared under
`hermetic::env_lock()` (new accessor sharing `isolate()`'s mutex). Note:
these tests must NOT call `hermetic::isolate()` — it holds the same env
mutex for its lifetime and combining the two deadlocks (hit once; recorded
in the test doc comment). fmt/clippy clean; workspace 283 passed / 6 failed
(the known dgrep LMDB sandbox failures).

## Stage 4 — Wire config into `index` / `search` / `report` resolution

Merge point is fila-cli only; libs keep their current request APIs.

| # | Step | % | Lines |
|---|------|---|-------|
| 4.1 | `run_index`: resolve `model`/`enrich` as flag > `fila.toml` `[index]` > default; populate `IndexRequest` | 100% | `fila-cli/src/main.rs` (`run_index`), `fila-cli/src/resolution.rs` |
| 4.2 | `run_search`/search path: resolve `max_results`, `rerank`, `rerank_top`, `rrf_k`, `vector_only` from `[search]`; flag overrides | 100% | `fila-cli/src/main.rs` (`run_search`, `run_trace`), `fila-cli/src/resolution.rs` |
| 4.3 | `run_report`: unchanged behavior (scanner fields already flow through `ScanRequest`), but config now comes from `fila.toml` via Stage 1 rename | 100% | already landed in Stages 1–3 (`brahm::analyze` loads the full schema) |
| 4.4 | Model-mismatch guard: at search time, warn (stderr; suppressed in json/quiet) when the index was built with a different model than config/flag specifies | 100% | `fila-cli/src/demongrep.rs` (`search`), `fila-cli/src/resolution.rs` (`recorded_index_model`) |
| 4.5 | Tests: flag-over-config precedence for `model`/`enrich`; search tuning keys from config; mismatch warning fires | 100% | `fila-cli/src/resolution.rs` tests (13), `fila-cli/src/config.rs` (`load_for_indexing`, 4) |

- [x] **Stage 4 complete**
- Verifiable state: indexing twice with `--enrich` only via `fila.toml`
  produces identical embeddings; omitting the flag and the config key uses
  the default; `fila search` with a mismatched-model index warns on stderr.

Stage 4 notes:

- **Resolution lives in a new module**, `fila-cli/src/resolution.rs`
  (`EffectiveIndex`/`EffectiveSearch`, `resolve_index`/`resolve_search`/
  `resolve_search_model`/`recorded_index_model`), with unit tests covering
  every precedence tier. Migrated flags became tri-state (`Option`/plain
  bool, no clap `default_value`) so "flag absent" is distinguishable from
  "flag equals the default"; built-in defaults now live in `SearchConfig`.
- **`--enrich` was removed from `fila index`** (a deviation from the step
  table, which implied a flag tier): a per-invocation `--enrich` is exactly
  the drift `[index].enrich` pins against, and the plan's own rationale
  ("must be recorded, not per-run") rules out a flag. `enrich` is
  config-only; the verifiable state ("twice with `--enrich` only via
  `fila.toml`") reads consistently with this.
- **Merged flags are ORs, never off-switches**: `--rerank` and
  `--vector-only` can turn retrieval quality/mode on for one run but cannot
  turn a config-pinned `true` off; `--rrf-k`, `--rerank-top`, and
  `-m/--max-results` (numeric) are plain flag-wins overrides.
- **`--config <path>` added to `index`/`search`/`trace`** (long-only; `-c`
  collides with `search --content`). Loading is strict via
  `FilaConfig::load_for_indexing`: explicit path must load, a discovered
  but broken `fila.toml` is a hard error (a silently ignored config could
  flip the embedding model), missing file yields defaults.
- **Model-mismatch guard is a stderr `tracing::warn`** (per the plan), not
  a hard error: `demongrep::search` compares the requested model against
  `metadata.json`'s `model_short_name` and warns on mismatch; json/quiet
  never initialize tracing, so the warning is suppressed there by
  contract. The recorded model still wins when nothing was explicitly
  requested (pre-existing `resolve_index_model` behavior).
- **Search model precedence**: flag > `[index] model` > the index's
  recorded model > built-in default. `trace` also flows `[index] model`
  through `unify::trace` (new `model` param) and `[search].max_results`
  for its seed count; the other `[search]` tuning keys are not yet
  surfaced by `trace`'s flags — left to the consolidation plan.
- **`ModelChoice` removed** from `demongrep.rs` (its parse-or-error role
  moved to `resolution::parse_model`, whose error lists valid models
  instead of pointing at `--help`).
- Verified: fmt/clippy clean (except the pre-existing dgrep
  `global_store_migration` warning); `cargo test --workspace` green
  except the known dgrep LMDB sandbox failures. Binary-level checks:
  `index --dry-run` shows the default model with no config, `[index]
  model`/`enrich` from `fila.toml`, flag override wins, a typo'd key is a
  hard error, explicit `--config` bypasses a broken discovered file, and
  the mismatch warning fires on stderr in text mode and is suppressed in
  json. The enrich-via-config end-to-end and the 3 `--features ml` tests
  hit the sandbox LMDB semaphore denial (`ipc-sysv-sem`) — expected
  failures, to be re-run outside the sandbox per the plan.

## Stage 5 — Final polish (last steps; editing affordance)

Hand-editing TOML remains the interface until here.

| # | Step | % | Lines |
|---|------|---|-------|
| 5.1 | Decide editing affordance: (a) keep hand-editing + `config init --force` regeneration, (b) `config set <key> <value>` writing TOML, or (c) `config init` idempotent-merge of missing keys only. Prefer (c) — no set-command surface, no comment loss | 100% | `fila-cli/src/config.rs` (`init_default`, `merge_missing_keys`), `fila-cli/src/main.rs` (`run_config`) |
| 5.2 | Document the `fila.toml` schema (all keys, defaults, precedence) in README/`--help` | 100% | `fila-cli/docs/fila-toml.md`, `README.md`, `fila-cli/src/main.rs` (help text) |
| 5.3 | (Optional, separate concern) user-tier `$FILAMENT_HOME/config.toml` for cache dirs under the same group — only if repo-tier proves insufficient | 100% (deferred with rationale) | `fila-cli/docs/stage5-3-user-tier-config.md` |

- [x] **Stage 5 complete**
- Verifiable state: chosen editing affordance implemented or consciously
  deferred with rationale recorded; schema documented.

Stage 5 notes:

- **5.1 — option (c) chosen and implemented (user-confirmed).**
  `fila config init` is now idempotent: with no existing file it writes the
  full default (as before); with an existing file and no `--force` it merges
  — appending every missing `[section]`/key from the defaults via
  `toml_edit`, so existing values, comments (including trailing), key
  ordering, and the user's first line all survive. `--force` still fully
  regenerates. `init_default` returns `(PathBuf, InitOutcome)`
  (`Created`/`Merged`/`Regenerated`) and `run_config` prints the matching
  verb. The old "file exists; pass --force to overwrite" error is gone —
  merging is always safe; a file that parses but fails validation (or fails
  to parse) is a hard error and is left untouched. The merged document is
  re-parsed and validated before the write, so a merge can never leave a
  broken file.
- **`toml_edit = "0.22"` added to fila-cli** — the exact version `toml 0.8`
  already resolves in the lockfile (no new dependency graph entries; the
  Cargo.toml comment records why). Merge tests: fills missing sections,
  fills missing keys within sections, preserves comments/ordering,
  idempotent (byte-identical second merge), rejects broken files without
  touching them, `--force` regenerates.
- **5.2 — schema documented** in `fila-cli/docs/fila-toml.md`: every key
  with type/default/meaning, the precedence chain (flag > `fila.toml` >
  default; env over cache dirs; search-model's recorded-index tier), the
  exclusion defaults, the flag-override rules (numeric wins; `--rerank`/
  `--vector-only` are on-switches only), and the env-var table. Linked from
  the root README (Storage section) and the `fila config` command help.
  `config show`'s trailing hint updated for the new merge semantics.
- **5.3 — deferred with rationale recorded** in
  `fila-cli/docs/stage5-3-user-tier-config.md` (user direction: consider
  ramifications under `index --global`). Key points: `--global` resolves its
  store path through `paths::config_dir()` at call time and plain `fila
  search` must see the same path, so a user-tier file would have to be
  global anyway — which is what `FILAMENT_HOME` already is; making the
  dependency-free `dgrep::paths` leaf read TOML would invert dependencies;
  and user-tier drift-across-repos is the opposite of the repo-tier drift
  this plan pins against. No repo-tier insufficiency was observed.
- Verified: `cargo fmt --check` clean; `cargo clippy --workspace
  --all-targets` clean (except the pre-existing dgrep `global_store_migration`
  warning); `cargo test -p brahm -p fila-cli -p fila-hash` 205 passed / 0
  failed; dgrep suite green except the 6 known `vectordb::store` LMDB
  sandbox failures. Binary-level: merge preserves a `# pinned` trailing
  comment and fills the remaining sections; second merge is byte-identical;
  a typo'd key errors pointing at the key and leaves the file untouched;
  `config show` still renders every key with sources.

---

## Verification (applies to every stage)

```sh
cargo clippy --workspace --all-targets
cargo test --workspace
```

### Known-expected sandbox failures — do not treat as regressions

**6 tests are expected to fail inside the sandbox** because they need an
internet connection (model/weight downloads, e.g. dgrep `ml` tests) or LMDB
SysV semaphores (denied by the sandbox). These failures are expected, not
regressions introduced by this plan; the author must run them manually outside
the sandbox to confirm they still pass after each stage.

---

## Risks / notes

- `fila.toml` becomes a cross-tool file (brahm scanner + dgrep index/search).
  State this in the file's own header docs; ownership moves from brahm to
  fila-cli/filament-wide.
- `deny_unknown_fields` (Stage 2.4) is a hard break for anyone with a stale
  `brahm.toml`-era file — acceptable per the no-fallback decision, and the
  `schema_version` bump (Stage 1.5) makes the break discoverable.
- Model-mismatch guard (Stage 4.4) mitigates but cannot eliminate config
  drift; `config show` with source annotation is the debugging tool.
- Do not start this plan before consolidation Stage 2 lands: `config init`
  depends on the lib-side init function it produces.