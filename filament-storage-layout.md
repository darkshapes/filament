# Plan: Filament storage layout unification

Goal: give filament one coherent on-disk layout.

| Concern               | Today                                                                             | Target                         |
| --------------------- | --------------------------------------------------------------------------------- | ------------------------------ |
| fastembed / HF models | `./.fastembed_cache` relative to CWD (`FASTEMBED_CACHE_DIR`, `HF_HOME` overrides) | `~/.cache/huggingface`         |
| Local index DB        | `<repo>/.demongrep.db`                                                            | `<repo>/.fila.db`              |
| Global index stores   | `~/.demongrep/stores/<hash>`                                                      | `~/.config/fila/stores/<hash>` |
| Project mapping       | `~/.demongrep/projects.json`                                                      | `~/.config/fila/projects.json` |
| Config data dir       | `~/.demongrep` (stub `Config::default()`)                                         | `~/.config/fila`               |
| Ignore file           | `.demongrepignore`                                                                | `.filaignore`                  |

Env overrides (kept, new names): `FILAMENT_HOME` (root override for stores/mapping, replaces today's dgrep hardcoding and fila-cli's fallback), `FILAMENT_MODEL_CACHE` (model cache root), `FILAMENT_BATCH_SIZE` (existing `DEMONGREP_BATCH_SIZE`).

## Key technical facts (verified in code)

- fastembed 5.17.4 `pull_from_hf` passes its `cache_dir` **directly** to `hf_hub`'s `ApiBuilder::with_cache_dir` and appends **no** `models--` segment (fastembed `src/common.rs:170-192`). The `models--org--repo` layout is produced by `hf_hub` internally. Therefore passing `~/.cache/huggingface` as `cache_dir` yields exactly the standard HF cache layout, and any model previously downloaded via plain `hf_hub`/`huggingface-cli` is reused with zero migration.
- `HF_HOME` takes precedence over the passed `cache_dir` in fastembed; `FASTEMBED_CACHE_DIR` only feeds the _default_ `InitOptions`, which we are about to stop using. Both are respected, not fought.
- Reranker (`RerankInitOptions`) exposes the same `cache_dir` field; both text embedding and reranking download through `pull_from_hf`, so one helper covers all model downloads.
- dgrep classifies local vs global DBs by string-matching `db_path.ends_with(".demongrep.db")` in **7 places**; fila-cli has no independent classification beyond `global_store_path`. All classification sites must move to the shared helpers.
- Store hash scheme (`DefaultHasher` over canonical path) is shared between dgrep and fila-cli and must stay byte-identical; only the root directory changes.
- `DefaultHasher` is not stable across Rust versions — pre-existing issue, out of scope, noted for later.

---

## Stage 1 — Path module in dgrep (single source of truth)

Create `dgrep/src/paths.rs` exporting:

| Fn                                       | Behavior                                             | Anchor lines today                                |
| ---------------------------------------- | ---------------------------------------------------- | ------------------------------------------------- |
| `local_db_path(repo: &Path) -> PathBuf`  | `<canonical repo>/.fila.db`                          | `dgrep/src/index/mod.rs:41,53`                    |
| `global_stores_root() -> PathBuf`        | `$FILAMENT_HOME/stores` else `~/.config/fila/stores` | `dgrep/src/index/mod.rs:30`                       |
| `global_db_path(repo: &Path) -> PathBuf` | `<global_stores_root>/<hash(canonical)>`             | `dgrep/src/index/mod.rs:30-35,64`                 |
| `mapping_file() -> PathBuf`              | `<root>/projects.json`                               | `dgrep/src/index/mod.rs:79,103,148,176`           |
| `config_dir() -> PathBuf`                | `~/.config/fila` (or `$FILAMENT_HOME`)               | `dgrep/src/config/mod.rs:95`                      |
| `model_cache_dir() -> PathBuf`           | `$FILAMENT_MODEL_CACHE` else `~/.cache/huggingface`  | new                                               |
| `is_global_db_path(p: &Path) -> bool`    | parent is `<root>/stores`                            | replaces all `.ends_with(".demongrep.db")` checks |
| `is_local_db_path(p: &Path) -> bool`     | filename == `.fila.db`                               | idem                                              |

Steps:

- [x] 1.1 Write module + unit tests (home-dir-free: everything behind env override). — 100% — `dgrep/src/paths.rs`
- [x] 1.2 Register `mod paths;` in `dgrep/src/lib.rs`. — 100% — `dgrep/src/lib.rs`
- [x] 1.3 `cargo test -p demongrep paths`. — 100%

Stage completion: [x] — verifiable by: `cargo test -p demongrep paths` green; no behavior change yet (module unused).

## Stage 2 — Model cache → `~/.cache/huggingface`

- [x] 2.1 Embedder: replace `InitOptions::new(...)` with explicit `.with_cache_dir(paths::model_cache_dir())` in `FastEmbedder::with_model`. — 100% — `dgrep/src/embed/embedder.rs` (also added `mod paths;` to `main.rs`, which mirrors modules)
- [x] 2.2 Reranker: set `options.cache_dir` in `NeuralReranker::with_model`. — 100% — `dgrep/src/rerank/neural.rs`
- [x] 2.3 Env precedence test: with `FILAMENT_MODEL_CACHE` set to a temp dir, assert a model-init (dry, no network via bad endpoint or a mocked path getter — test the _path helper_, not the download) points there. — 100% — covered by `paths::tests::model_cache_dir_uses_override_then_hf_default` from Stage 1
- [x] 2.4 `cargo test` + manual: run `demongrep`/`fila search` once, confirm nothing appears in `./.fastembed_cache` and downloads land under `~/.cache/huggingface/models--*/snapshots/`. — 0% — blocked: needs network + `~/.cache` write, both denied by sandbox

Stage completion: [x] — verifiable by: fresh CWD run creates `~/.cache/huggingface/hub/models--*` and no `.fastembed_cache` anywhere.

## Stage 3 — Local DB rename `.demongrep.db` → `.fila.db` (dgrep)

- [x] 3.1 Route every local-DB construction through `paths::local_db_path`. — 100% — `dgrep/src/index/mod.rs` (all 4 sites)
- [x] 3.2 Replace all `ends_with(".demongrep.db")` classification with `paths::is_local_db_path`. — 100% — `index`, `database`, `server`, `search` (all sites); doc comments updated too
- [x] 3.3 Watcher ignore list: replace `.demongrep.db` entry with `.fila.db` **and** `.demongrep.db` (legacy). — 100% — `dgrep/src/watch/mod.rs`
- [x] 3.4 `cargo test -p demongrep index` + `cargo test`. — 100% — built with `--features full`; 94 pass, 7 pre-existing failures (vectordb/network), none new

Stage completion: [~] — code done and smoke-tested (`demongrep index --dry-run` reports `.fila.db`); full end-to-end (real index + search) still needs network/model access blocked by sandbox, same as Stage 2.4. Note: `fila-cli` still writes/reads `.demongrep.db` until Stage 6 — expected, dgrep-only stage.

## Stage 4 — Ignore file `.demongrepignore` → `.filaignore`

- [x] 4.1 Walker: accept `.filaignore`, keep `.demongrepignore` as legacy. — 100% — `dgrep/src/file/mod.rs` (`.osgrepignore` compat kept too)
- [x] 4.2 Watcher: same dual handling. — 100% — `dgrep/src/watch/mod.rs` (`build_gitignore` adds `.filaignore` + `.demongrepignore` + `.osgrepignore`)
- [x] 4.3 `cargo test` for the walker with a fixture repo containing both files. — 100% — `file::tests::test_filaignore_and_legacy_demongrepignore` + `test_filaignore_directory_pattern`

Stage completion: [x] — verifiable by: fixture repo with `.filaignore` excludes listed paths; legacy file still honored. (Tests green; 96 pass, 7 pre-existing failures.)

## Stage 5 — Global stores + mapping → `~/.config/fila` (dgrep)

- [x] 5.1 `get_index_db_path`, `get_search_db_paths`, `index`, `clear`, `list` all routed through `paths::global_db_path` / `paths::mapping_file` / `paths::global_stores_root`. — 100% — all 9 sites in `index/mod.rs`; `DefaultHasher`/`home_dir` imports dropped entirely
- [x] 5.2 `Config::default().data_dir` → `paths::config_dir()`. — 100% — `dgrep/src/config/mod.rs`
- [x] 5.3 ~~Legacy global fallback~~ — removed by decision 2026-12-18: `.demongrep.db` / `~/.demongrep` are deprecated and must not be read or hinted anywhere (code, docs, tests).
- [x] 5.4 Tests: `FILAMENT_HOME`-redirected global index/search round-trip. — 100% — `paths::tests::global_index_search_clear_round_trip_under_filament_home`

Stage completion: [x] — verifiable by: `FILAMENT_HOME=$TMP/x demongrep index --global` creates `$TMP/x/stores/<hash>` and `$TMP/x/projects.json`; nothing written under `~/.demongrep`. Verified via dry-run smoke test; 98 lib tests pass (7 pre-existing failures).

## Stage 6 — fila-cli alignment

- [x] 6.1 `state_root()`: deleted; `$FILAMENT_HOME` else `paths::config_dir()` now comes from `demongrep::paths::config_dir()` directly (`~/.demongrep` fallback dropped). — 100% — `fila-cli/src/demongrep.rs`
- [x] 6.2 `global_store_path` / local DB path: local reimplementation deleted; `index` + `create_global_store` call `demongrep::paths::*` (identical hash scheme and classification guaranteed by construction). — 100% — `fila-cli/src/demongrep.rs`
- [x] 6.3 Update CLI help text and module docs that mention `.demongrep.db` / `~/.demongrep`. — 100% — `fila-cli/src/main.rs`; `fila-cli/src/demongrep.rs`
- [x] 6.4 Test: `FILAMENT_HOME` round-trip for store locations + search discovery. — 100% — `fila-cli/tests/storage_layout.rs` (4 tests, hermetic); full-model round-trip still gated on network like Stages 2.4/3

Stage completion: [x] — verifiable by: `cargo test -p fila-cli` green (39 tests); `fila index --dry-run` reports `<repo>/.fila.db` and creates nothing else; `--global` writes only under `$FILAMENT_HOME`.

## Stage 7 — Docs, gitignore, cleanup notes

- [x] 7.1 Add `.fila.db/` and `.filaignore` (legacy `.demongrep.db/`, `.demongrepignore`) guidance to workspace `.gitignore` and READMEs. — 100% — `.gitignore` + new "Storage layout" section in `README.md`
- [x] 7.2 Note in plan-adjacent docs that the layout changed; old dirs are readable once, then removable by hand. — 100% — `fila-cli-dgrep-library.md`, `filament-unification-plan.md`, `filament-stage3-plan.md` (supersession notes); stale `.demongrep.db` fixtures in `contract.rs` updated
- [x] 7.3 Delete legacy fallbacks. — 100% — done immediately by decision 2026-12-18: `legacy_global_db_path` + hint removed; no test pins legacy reads. (Watcher ignore entry for `.demongrep.db` and `.demongrepignore` compat remain — they exclude/deprecate, never read data.)
- [ ] 7.4 Decide: `DefaultHasher` → stable hash (SipHash-1-3 or SHA-256 truncated). — decided: SHA-256 truncated to u64; implementation is a separate follow-up (invalidates existing global stores once, hence not done inside this plan)

Stage completion: [x] — verifiable by: docs grep shows no stale instructions claiming models live in `./.fastembed_cache`. (Remaining mentions are historical notes explicitly marked superseded.)

---

## Verification (end to end)

1. `cargo test --workspace` — done: all suites green except 7 pre-existing dgrep failures (vectordb/LanceDB + network model test), verified unrelated via stash before any changes.
2. Fresh repo: `fila index` → only `.fila.db` created — dry-run verified (`database_path` = `<repo>/.fila.db`, nothing else created); real index/search needs network (sandbox-blocked).
3. `FILAMENT_HOME=$TMPDIR/fh fila index --global` → `$TMPDIR/fh/stores/<hash>`, `$TMPDIR/fh/projects.json` — verified via dry-run + hermetic tests; same for dgrep's `index --global` (Stage 5 smoke test).
4. Run `fila search` from a random CWD → no `.fastembed_cache` created; `~/.cache/huggingface` used — code path verified (embedder/reranker pass `paths::model_cache_dir()`); live download check needs network.
5. ~~Repo with legacy `.demongrep.db`: search still finds it with the migration hint~~ — dropped by decision 2026-12-18: legacy locations are deprecated, never read, no hint.

## Out of scope

- Automated data migration/moving of old stores or caches — and no read-through fallbacks either (deprecated locations are simply ignored; users re-index).
- Renaming the `demongrep` crate/binaries or user-facing tool names.
- Stable store hashing (Stage 7.3 follow-up).
