# Plan: Filament storage layout unification

Goal: give filament one coherent on-disk layout.

| Concern | Today | Target |
|---|---|---|
| fastembed / HF models | `./.fastembed_cache` relative to CWD (`FASTEMBED_CACHE_DIR`, `HF_HOME` overrides) | `~/.cache/huggingface` |
| Local index DB | `<repo>/.demongrep.db` | `<repo>/.fila.db` |
| Global index stores | `~/.demongrep/stores/<hash>` | `~/.config/fila/stores/<hash>` |
| Project mapping | `~/.demongrep/projects.json` | `~/.config/fila/projects.json` |
| Config data dir | `~/.demongrep` (stub `Config::default()`) | `~/.config/fila` |
| Ignore file | `.demongrepignore` | `.filaignore` |

Env overrides (kept, new names): `FILAMENT_HOME` (root override for stores/mapping, replaces today's dgrep hardcoding and fila-cli's fallback), `FILAMENT_MODEL_CACHE` (model cache root), `FILAMENT_BATCH_SIZE` (existing `DEMONGREP_BATCH_SIZE`).

## Key technical facts (verified in code)

- fastembed 5.17.4 `pull_from_hf` passes its `cache_dir` **directly** to `hf_hub`'s `ApiBuilder::with_cache_dir` and appends **no** `models--` segment (fastembed `src/common.rs:170-192`). The `models--org--repo` layout is produced by `hf_hub` internally. Therefore passing `~/.cache/huggingface` as `cache_dir` yields exactly the standard HF cache layout, and any model previously downloaded via plain `hf_hub`/`huggingface-cli` is reused with zero migration.
- `HF_HOME` takes precedence over the passed `cache_dir` in fastembed; `FASTEMBED_CACHE_DIR` only feeds the *default* `InitOptions`, which we are about to stop using. Both are respected, not fought.
- Reranker (`RerankInitOptions`) exposes the same `cache_dir` field; both text embedding and reranking download through `pull_from_hf`, so one helper covers all model downloads.
- dgrep classifies local vs global DBs by string-matching `db_path.ends_with(".demongrep.db")` in **7 places**; fila-cli has no independent classification beyond `global_store_path`. All classification sites must move to the shared helpers.
- Store hash scheme (`DefaultHasher` over canonical path) is shared between dgrep and fila-cli and must stay byte-identical; only the root directory changes.
- `DefaultHasher` is not stable across Rust versions — pre-existing issue, out of scope, noted for later.

---

## Stage 1 — Path module in dgrep (single source of truth)

Create `dgrep/src/paths.rs` exporting:

| Fn | Behavior | Anchor lines today |
|---|---|---|
| `local_db_path(repo: &Path) -> PathBuf` | `<canonical repo>/.fila.db` | `dgrep/src/index/mod.rs:41,53` |
| `global_stores_root() -> PathBuf` | `$FILAMENT_HOME/stores` else `~/.config/fila/stores` | `dgrep/src/index/mod.rs:30` |
| `global_db_path(repo: &Path) -> PathBuf` | `<global_stores_root>/<hash(canonical)>` | `dgrep/src/index/mod.rs:30-35,64` |
| `mapping_file() -> PathBuf` | `<root>/projects.json` | `dgrep/src/index/mod.rs:79,103,148,176` |
| `config_dir() -> PathBuf` | `~/.config/fila` (or `$FILAMENT_HOME`) | `dgrep/src/config/mod.rs:95` |
| `model_cache_dir() -> PathBuf` | `$FILAMENT_MODEL_CACHE` else `~/.cache/huggingface` | new |
| `is_global_db_path(p: &Path) -> bool` | parent is `<root>/stores` | replaces all `.ends_with(".demongrep.db")` checks |
| `is_local_db_path(p: &Path) -> bool` | filename == `.fila.db` | idem |

Steps:

- [ ] 1.1 Write module + unit tests (home-dir-free: everything behind env override). — 0% — n/a (new file)
- [ ] 1.2 Register `mod paths;` in `dgrep/src/lib.rs`. — 0% — `dgrep/src/lib.rs`
- [ ] 1.3 `cargo test -p demongrep paths`.

Stage completion: [ ] — verifiable by: `cargo test -p demongrep paths` green; no behavior change yet (module unused).

## Stage 2 — Model cache → `~/.cache/huggingface`

- [ ] 2.1 Embedder: replace `InitOptions::new(...)` with explicit `.with_cache_dir(paths::model_cache_dir())` in `FastEmbedder::with_model`. — 0% — `dgrep/src/embed/embedder.rs:267-271`
- [ ] 2.2 Reranker: set `options.cache_dir` in `NeuralReranker::with_model`. — 0% — `dgrep/src/rerank/neural.rs:36-39`
- [ ] 2.3 Env precedence test: with `FILAMENT_MODEL_CACHE` set to a temp dir, assert a model-init (dry, no network via bad endpoint or a mocked path getter — test the *path helper*, not the download) points there. — 0% — tests in `dgrep/src/paths.rs`
- [ ] 2.4 `cargo test` + manual: run `demongrep`/`fila search` once, confirm nothing appears in `./.fastembed_cache` and downloads land under `~/.cache/huggingface/models--*/snapshots/`.

Stage completion: [ ] — verifiable by: fresh CWD run creates `~/.cache/huggingface/models--*` and no `.fastembed_cache` anywhere.

## Stage 3 — Local DB rename `.demongrep.db` → `.fila.db` (dgrep)

- [ ] 3.1 Route every local-DB construction through `paths::local_db_path`. — 0% — `dgrep/src/index/mod.rs:41,53,133,208`
- [ ] 3.2 Replace all `ends_with(".demongrep.db")` classification with `paths::is_local_db_path`. — 0% — `dgrep/src/index/mod.rs:627,742,765,769`; `dgrep/src/database/mod.rs:96,322`; `dgrep/src/server/mod.rs:271`; `dgrep/src/search/mod.rs:109,164`
- [ ] 3.3 Legacy read fallback: in `get_search_db_paths`, if `.fila.db` is absent but `.demongrep.db` exists, use the latter and print a one-line hint to run `fila index --force` (delete in a later cleanup; do not silently migrate — vector store format is fine, but the rename is user-visible). — 0% — `dgrep/src/index/mod.rs:47-70`
- [ ] 3.4 Watcher ignore list: replace `.demongrep.db` entry with `.fila.db` **and** `.demongrep.db` (legacy). — 0% — `dgrep/src/watch/mod.rs:74`
- [ ] 3.5 `cargo test -p demongrep index` + `cargo test`.

Stage completion: [ ] — verifiable by: `demongrep index` in a scratch repo creates `.fila.db`; `demongrep search` finds it; stats label it "Local".

## Stage 4 — Ignore file `.demongrepignore` → `.filaignore`

- [ ] 4.1 Walker: accept `.filaignore`, keep `.demongrepignore` as legacy. — 0% — `dgrep/src/file/mod.rs:110`
- [ ] 4.2 Watcher: same dual handling. — 0% — `dgrep/src/watch/mod.rs:60-63`
- [ ] 4.3 `cargo test` for the walker with a fixture repo containing both files.

Stage completion: [ ] — verifiable by: fixture repo with `.filaignore` excludes listed paths; legacy file still honored.

## Stage 5 — Global stores + mapping → `~/.config/fila` (dgrep)

- [ ] 5.1 `get_index_db_path`, `get_search_db_paths`, `index`, `clear`, `list` all routed through `paths::global_db_path` / `paths::mapping_file` / `paths::global_stores_root`. — 0% — `dgrep/src/index/mod.rs:30,64,76-79,103,148,176,209-213,634-637`
- [ ] 5.2 `Config::default().data_dir` → `paths::config_dir()`. — 0% — `dgrep/src/config/mod.rs:95`
- [ ] 5.3 Legacy global fallback in `get_search_db_paths`: if no store at the new root for this repo but one exists at `~/.demongrep/stores/<same hash>`, include it with a re-index hint. — 0% — `dgrep/src/index/mod.rs:47-70`
- [ ] 5.4 Tests: `FILAMENT_HOME`-redirected global index/search/clear round-trip (no touching real home dir).

Stage completion: [ ] — verifiable by: `FILAMENT_HOME=$TMP/x demongrep index --global` creates `$TMP/x/stores/<hash>` and `$TMP/x/projects.json`; nothing written under `~/.demongrep`.

## Stage 6 — fila-cli alignment

- [ ] 6.1 `state_root()`: `$FILAMENT_HOME` else `paths::config_dir()` (drop the `~/.demongrep` fallback). — 0% — `fila-cli/src/demongrep.rs:299-307`
- [ ] 6.2 `global_store_path` / local DB path: delete the local reimplementation, call `demongrep::paths::*` (guarantees identical hash scheme and classification). — 0% — `fila-cli/src/demongrep.rs:89,310-317`
- [ ] 6.3 Update CLI help text and module docs that mention `.demongrep.db` / `~/.demongrep`. — 0% — `fila-cli/src/main.rs:134`; `fila-cli/src/demongrep.rs:4,54`
- [ ] 6.4 Test: `FILAMENT_HOME` round-trip for `fila index --global` + `fila search`.

Stage completion: [ ] — verifiable by: `cargo test -p fila-cli` green; `fila index` creates `<repo>/.fila.db` only.

## Stage 7 — Docs, gitignore, cleanup notes

- [ ] 7.1 Add `.fila.db/` and `.filaignore` (legacy `.demongrep.db/`, `.demongrepignore`) guidance to workspace `.gitignore` and READMEs. — 0% — `README.md`
- [ ] 7.2 Note in plan-adjacent docs (`fila-cli-dgrep-library.md`, `filament-unification-plan.md`) that the layout changed; old dirs are readable once, then removable by hand. — 0% — those files
- [ ] 7.3 Decide (separate follow-up, not this plan): delete legacy fallbacks in the next release; `DefaultHasher` → stable hash (SipHash-1-3 or SHA-256 truncated) to stop invalidating global stores on toolchain upgrades.

Stage completion: [ ] — verifiable by: docs grep shows no stale instructions claiming models live in `./.fastembed_cache`.

---

## Verification (end to end)

1. `cargo test --workspace` green.
2. Fresh repo: `fila index` → only `.fila.db` created; `fila search "query"` works.
3. `FILAMENT_HOME=$TMPDIR/fh fila index --global` → `$TMPDIR/fh/stores/<hash>`, `$TMPDIR/fh/projects.json`.
4. Run `fila search` from a random CWD → no `.fastembed_cache` created; `~/.cache/huggingface` used.
5. Repo with legacy `.demongrep.db`: search still finds it with the migration hint (Stage 3.3).

## Out of scope

- Automated data migration/moving of old stores or caches (read-through fallbacks only).
- Renaming the `demongrep` crate/binaries or user-facing tool names.
- Stable store hashing (Stage 7.3 follow-up).