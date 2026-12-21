# Plan: Unify file metadata on LMDB (retire JSON `file_meta.json` store)

## Goal

One metadata system (`VectorStore`'s LMDB `file_metadata` named DB), one
reindex check, one mtime helper, one version constant (`SCHEMA_VERSION`).
`FileMetaStore` (`src/cache/file_meta.rs`) and its JSON persistence are
retired. Additionally, fix the latent bug both check copies carry: when the
hash matches after an mtime/size change (e.g. `touch`), the stored mtime must
be updated so unchanged files stop paying a full BLAKE3 read on every run.

## Decisions

- **Surviving API lives on `VectorStore`** (`src/vectordb/store.rs`):
  `check_file_needs_reindex`, `update_file_metadata`, `remove_file_metadata`,
  `find_deleted_files`, plus a new `tracked_files` and reuse of
  `file_metadata_stats` / `save_db_metadata`.
- **Version constant**: keep `SCHEMA_VERSION = 2` in `src/vectordb/store.rs`.
  Bump to **3** only if Stage 1 changes the on-disk `FileMeta` shape (see
  stage 1, step 3); otherwise existing v2 LMDB stores stay valid and no
  re-index is forced.
- **Model/dimension invalidation**: the LMDB side currently has no wipe-on-
  model-change logic (`FileMetaStore::load_or_create` had it). Stage 1 must
  preserve that behavior via `get_db_metadata` + a full re-index, otherwise a
  model switch silently searches against stale embeddings.
- **No JSON→LMDB import.** Databases whose history exists only in
  `file_meta.json` (server-only / `--sync`-only builds) re-index once on
  first run after the change. Note this in the changelog.

## Migration notes / known call-site friction

- `check_file_needs_reindex` takes `&self`, `update_file_metadata` takes
  `&mut self`. The check happens in an earlier pass in `fila index`
  (`src/index/mod.rs:415`), so that flow is fine. `search --sync` and the
  watcher interleave check→mutate per file; both already mutate the same
  `VectorStore` owner in sequence, so no borrow conflict, but the loops must
  be restructured to hold the check result before taking `&mut self` (or the
  check must be split into a pure function over `Option<&FileMeta>` — see
  stage 2, step 4).
- `handle_file_modified` currently holds a `RwLock<FileMetaStore>` read guard
  across the check and a write guard across the update, with the
  `local_store` lock taken in between. Collapsing to one store removes that
  coordination but the lock ordering (chunker, embedding service, store)
  must stay as-is.
- `ServerState.file_meta` (`src/server/mod.rs:66`) and the
  `has_writable_store = local_store.is_some() && file_meta.is_some()` guard
  (`src/server/mod.rs:486`) reduce to `local_store.is_some()`.
- `mark_full_index`/`last_full_index`: LMDB `DbMetadata` already has this
  field and `save_db_metadata(.., mark_full_index)`. Server must call it in
  `initial_index` (JSON path called `mark_full_index()` at
  `src/server/mod.rs:476`).
  - six tests will fail because of LMDB sysv semaphores. `cargo test --workspace`
    must be run manually by the author outside the sandbox.

---

## Stage 1 — Consolidate the metadata model and check logic in `VectorStore`

Make `src/vectordb/store.rs` the single, correct implementation before any
caller is moved onto it.

| #   | Step                                                                                                                                                                                                                                                  | Lines                                                                                      | Done % |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ | ------ |
| 1   | Move `compute_hash` and `get_mtime` into `store.rs` (or a small `filaignore`-free helper module) as the single copies; delete `get_file_mtime` and the `crate::cache::FileMetaStore::compute_hash` call sites                                         | `store.rs:527–531`, `store.rs:551`, `store.rs:568`; originals `cache/file_meta.rs:108–117` | 100%   |
| 2   | Rewrite `check_file_needs_reindex`: on hash match after mtime/size change, update stored mtime+size in a write txn and return `(false, vec![])`. Keep the mtime+size fast path and the hash fallback                                                  | `store.rs:535–563`                                                                         | 100%   |
| 3   | Decide on-disk shape: if `FileMeta` gains/loses a field (e.g. mtime resolution change), bump `SCHEMA_VERSION` to 3 and keep the wipe-on-legacy logic in `index/mod.rs:386–403` authoritative. If shape is unchanged, keep version 2 and document that | `store.rs:19`, `index/mod.rs:386–403`                                                      | 100% (shape unchanged; version stays 2) |
| 4   | Extract the decision into a testable pure helper, e.g. `fn reindex_decision(stored: Option<&FileMeta>, cur: FileStat, cur_hash: &str) -> ReindexDecision`, so tests don't need LMDB for the logic branches                                            | `store.rs` (new)                                                                           | 100%   |
| 5   | Add `tracked_files()` to `VectorStore` (mirror of `file_meta.rs:177–179`) and confirm `file_metadata_stats` (`store.rs:663–677`) covers `FileMetaStore::stats` needs                                                                                  | `store.rs` (new)                                                                           | 100%   |
| 6   | Port model-change invalidation: in the index/sync entry points, if `get_db_metadata` reports a model/dimension change, clear `file_metadata` + chunks and re-index (parity with `cache/file_meta.rs:83–90`)                                           | `index/mod.rs:370–403`, `search/mod.rs:439–460`                                            | 50% (index entry point already errors out on model change + wipes legacy schemas; sync/server parity lands with Stages 2–3) |

- [x] **Stage 1 complete**

**Stage 1 notes (done 2026-12-20):**

- `check_file_needs_reindex` now takes `&mut self` (the touch-refresh writes).
  The `index` flow already owns the store mutably in an earlier pass — no caller
  change needed; Stages 2–3 must keep the restructure noted under "Migration
  notes" (hold the decision before taking `&mut self`, or use the pure
  `reindex_decision` helper directly).
- New-file checks return early without hashing (the hash is unused for `New`).
- `FileMeta` shape is unchanged → `SCHEMA_VERSION` stays 2; existing v2 LMDB
  stores remain valid, no forced re-index. The wipe-on-legacy logic in
  `index/mod.rs` stays authoritative.
- Tests: 4 pure `reindex_decision` tests (pass in sandbox) + 2 LMDB
  integration tests (`check_touch_updates_stored_mtime`,
  `check_changed_content_returns_old_chunk_ids`) — the LMDB ones need
  sysv semaphores and must be run outside the sandbox, like the six
  pre-existing store tests. The touch test asserts the stored mtime equals
  the on-disk mtime after the check (Stage 5 regression coverage rides along).

**Verification:** `cargo test` — new unit tests for `reindex_decision`
cover: unchanged (mtime+size match) → no reindex; touched file (mtime
differs, hash matches) → no reindex **and stored mtime updated** (second
call takes the fast path); changed content → `(true, old_chunk_ids)`;
new file → `(true, vec![])`. `fila index` behavior unchanged (no caller
moves yet).

## Stage 2 — Move `search --sync` onto `VectorStore`

| #   | Step                                                                                                                                            | Lines                                                       | Done % |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- | ------ |
| 1   | Delete `FileMetaStore::load_or_create` and the `use crate::cache::FileMetaStore` import; open `VectorStore` once and reuse it for sync + search | `search/mod.rs:7`, `search/mod.rs:444`, `search/mod.rs:454` | 100%   |
| 2   | Replace `file_meta.check_file` → `store.check_file_needs_reindex`                                                                               | `search/mod.rs:459`                                         | 100%   |
| 3   | Replace `file_meta.update_file` → `store.update_file_metadata` (both the empty-chunks branch and the normal branch)                             | `search/mod.rs:482`, `search/mod.rs:489`                    | 100%   |
| 4   | Replace `file_meta.find_deleted_files()` / `file_meta.remove_file` → `store.find_deleted_files()?` / `store.remove_file_metadata`               | `search/mod.rs:493–500`                                     | 100%   |
| 5   | Delete `file_meta.save(db_path)`; LMDB commits per call                                                                                         | `search/mod.rs:507`                                         | 100%   |

- [x] **Stage 2 complete**

**Stage 2 notes (done 2026-12-20):**

- `sync_database` now opens `VectorStore` once and uses it for the whole sync;
  no borrow conflict since `check_file_needs_reindex(&mut self)` runs inside
  the loop sequentially with the inserts.
- Model-change parity: `get_db_metadata` is compared against the requested
  model/dims; on mismatch the DB directory is wiped and the store reopened
  (matches the old `FileMetaStore::load_or_create` behaviour, which reset on
  model change). New DBs get fresh `DbMetadata` with no wipe.
- `update_file_metadata` re-hashes the file after indexing (unchanged from
  before — the check-then-index flow reads the file twice, as the JSON store
  also did); no correctness impact, only a second BLAKE3 pass.
- `cargo clippy` clean; `cargo test --lib` 103 passed, only the 8 known LMDB
  sysv-semaphore failures inside the sandbox (author runs those manually).
- Verification still pending the manual pass: `fila index` → `touch` a file →
  `fila search --sync` reports unchanged with no re-read; edit → old chunks
  replaced with no duplicates.

**Verification:** `cargo test`; manual: index a repo with `fila index`,
touch a file (no content change), run `fila search --sync` → file reported
unchanged, no BLAKE3 re-read on a second sync; edit a file → correct old
chunks deleted, new chunks inserted, no duplicates in results.

## Stage 3 — Move the server (watcher + `initial_index`) onto `VectorStore`

> **Detour (done before the migration):** while wiring the server onto the
> store, a latent bug in `VectorStore::get_db_metadata` was found — it
> synthesized the *requested* model's metadata on mismatch instead of
> reporting what was stored, so the wipe-on-model-change checks in `index`
> and (Stage 2's) `search --sync` could never fire. Fixed first per author
> approval; see `GET_DB_METADATA_FIX_PLAN.md`. `get_db_metadata()` now takes
> no arguments, returns `Option<DbMetadata>`, and comparison goes through
> `DbMetadata::is_current`.

| #   | Step                                                                                                                                                                                                                            | Lines                                                                            | Done % |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- | ------ |
| 1   | Remove `file_meta: Option<RwLock<FileMetaStore>>` from `ServerState`; drop the import; simplify `has_writable_store` to `local_store.is_some()`                                                                                 | `server/mod.rs:17`, `server/mod.rs:66`, `server/mod.rs:486`, `server/mod.rs:515` | 100%   |
| 2   | `initial_index`: build metadata via `store.update_file_metadata` in the existing per-file loop; call `store.save_db_metadata(model, dims, true)`; return only the `VectorStore`; update both call sites and their destructuring | `server/mod.rs:415–483`, `server/mod.rs:317–321`, `server/mod.rs:352–357`        | 100%   |
| 3   | `handle_file_modified`: check via `store.check_file_needs_reindex` under the store lock; update via `store.update_file_metadata`; keep lock ordering (chunker → embedding service → store)                                      | `server/mod.rs:591–659`                                                          | 100%   |
| 4   | `handle_file_deleted`: `store.remove_file_metadata(path)` returns the chunk IDs; delete them from the store                                                                                                                     | `server/mod.rs:661–689`                                                          | 100%   |
| 5   | Remove the post-batch `file_meta.save(...)` block; keep the `build_index` rebuild block                                                                                                                                         | `server/mod.rs:584–588`                                                          | 100%   |

- [x] **Stage 3 complete** (pending the author's manual test run)

**Stage 3 notes (done 2026-12-20):**

- `ServerState.file_meta` is gone; `serve` now keeps only the `VectorStore`s
  and both `initial_index` call sites return a single `VectorStore`.
- `initial_index` records per-file metadata via `store.update_file_metadata`
  and marks the full index with `store.save_db_metadata(name, dims, true)` —
  including the empty-tree branch, so the LMDB `db_metadata` record always
  exists after an initial index (parity with the JSON path's
  `mark_full_index` + `save`).
- Watcher handlers take the `local_store` write lock per operation; lock
  ordering is unchanged (check/delete → chunker → embedding service → insert
  → metadata). `remove_file_metadata` drops the metadata entry and returns
  the chunk IDs in one txn; the chunks are deleted in a second lock hold.
- `health`/`status` handlers previously read the model name from the JSON
  store; they now read it from the LMDB `db_metadata` via the new
  `model_report` helper (falls back to the default model when no DB is
  loaded, as before).
- Model-name keying note: the JSON store keyed on `short_name()`
  (`"minilm-l6-q"`), the LMDB `DbMetadata` (index/search paths) keys on
  `name()`. The server now uses `name()` consistently — old server-built DBs
  have no LMDB `db_metadata` record, so they fall through the `None` case
  (no false mismatch).
- Model-change wipe: not added to `serve` (the plan does not list it); the
  server reuses whatever DB exists, like before. `search --sync` (fixed in
  the `get_db_metadata` detour) will wipe a mismatched DB if the user runs
  it. Candidate for a later stage if desired.
- `cargo check`/`cargo clippy` clean (only the pre-existing warning in
  `tests/global_store_migration.rs`); `cargo test --lib` 103 passed, 9
  sandbox sysv-semaphore failures (8 pre-existing + the new
  `db_metadata_reports_stored_model_faithfully`). Author must run
  `cargo test -p demongrep` manually.

**Verification:** `cargo test`; manual: start server on a fresh DB (initial
index runs, metadata queryable from the LMDB `file_metadata` DB via a test
or `fila index` showing "Unchanged"); modify a watched file → re-index with
old chunks deleted; delete a watched file → chunks removed; `touch` a file →
no re-index.

## Stage 4 — Delete the JSON store and sweep

| #   | Step                                                                                                                                                                    | Lines                                              | Done % |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- | ------ |
| 1   | Delete `src/cache/file_meta.rs`; remove `pub mod cache` / re-exports from `src/lib.rs:4` and `src/cache/mod.rs:3` (check `embed`'s unrelated `mod cache` is untouched)  | `cache/file_meta.rs`, `cache/mod.rs:3`, `lib.rs:4` | 100%   |
| 2   | Grep for leftovers: `FileMetaStore`, `file_meta.json`, `FILENAME`, `check_file(`, `update_file(`, `tracked_files` on the old type                                       | repo-wide                                          | 100%   |
| 3   | Optionally delete a stale `file_meta.json` on store open (cheap one-time cleanup for upgraded DBs) — heuristic-free: `db_path.join("file_meta.json").exists()` → remove | `store.rs` `new()`                                 | 100%   |
| 4   | Update any docs/README/CHANGELOG mentioning `file_meta.json`; note the one-time re-index for JSON-only databases                                                        | docs                                               | 100%   |

- [x] **Stage 4 complete**

**Stage 4 notes (done 2026-12-20):**

- Scope call (author-approved): the whole unreferenced `src/cache` module went
  away, not just `file_meta.rs` — `cache/mod.rs`'s moka `EmbeddingCache` had
  zero importers (`embed` has its own `EmbeddingCache`/`CachedBatchEmbedder`),
  so it was deleted as dead code and `moka` came out of `dgrep/Cargo.toml`
  (and `Cargo.lock`). `embed`'s `mod cache` is untouched.
- **Field parity check** (author request): the deleted `cache::FileMeta` and
  the surviving `vectordb::store::FileMeta` are byte-identical in shape
  (`hash`, `mtime`, `size`, `chunk_count`, `chunk_ids`) — nothing was lost.
  `FileMetaStore`-only state that has no `VectorStore` counterpart:
  `model_name`/`dimensions`/`last_full_index`/`version` (all covered by
  `DbMetadata`), and `FileMetaStats` (covered by `file_metadata_stats`, minus
  the `total_size_mb()` convenience). Nothing to port.
- Leftover sweep clean: the only `file_meta.json` mention left is the cleanup
  in `store.rs::new`, and one historical comment in `search/mod.rs` referencing
  the retired type by name (kept intentionally). No docs/README/CHANGELOG
  mentioned it; `CONTRIBUTING.md`'s dedup bullet is struck through.
- Two out-of-tree fallout fixes (the sweep, step 2, repo-wide):
  - `fila-cli/src/demongrep.rs` still called the pre-detour
    `get_db_metadata(model, dims)` signature; migrated to
    `get_db_metadata()? + is_current(...)` (matching `index`/`search`).
  - `fila-hash/tests/integration.rs` hashed through
    `demongrep::cache::FileMetaStore::compute_hash`; re-pointed at the single
    `demongrep::vectordb::compute_hash` (re-exported from `vectordb/mod.rs`).
- `new()` now removes a stale `file_meta.json` after `create_dir_all`, before
  opening LMDB; failure is non-fatal (warning to stderr).
- `cargo check --all-targets` clean; `cargo clippy --all-targets` clean except
  the pre-existing `tests/global_store_migration.rs` warning; `cargo test
  --lib` 99 passed, 9 sandbox sysv-semaphore failures (same known set minus
  the 3 deleted file_meta tests); the rest of the workspace passes
  (`cargo test --workspace --exclude demongrep` green, including the
  re-pointed `fila-hash` integration test). Author must re-run
  `cargo test -p demongrep` manually.

**Verification:** `cargo build && cargo test && cargo clippy` clean;
`grep -rn "file_meta.json\|FileMetaStore" src/` returns nothing; existing
v2 LMDB databases open without wipe (`fila index` reports "Database is up to
date"); a JSON-only database re-indexes once, then reports up to date.

## Stage 5 — Test hygiene

| #   | Step                                                                                                                                                                                                                                                                 | Lines                        | Done % |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------- | ------ |
| 1   | Move `cache/file_meta.rs` tests that still apply into `store.rs` tests or a dedicated `tests/` file: store round-trip (persistence across reopen), legacy-version reset (`test_legacy_version_store_is_reset` → LMDB equivalent), `compute_hash` matches `fila_hash` | `cache/file_meta.rs:232–317` | 100%   |
| 2   | Add regression test: touch file → check → check again → second check does not hash (assert via timing spy or by asserting stored mtime updated)                                                                                                                      | `store.rs` tests             | 100%   |
| 3   | Add regression test for the stale-ID scenario: after `fila index` re-indexes a file, a subsequent `check_file_needs_reindex` returns the **new** chunk IDs, never JSON-era ones                                                                                      | `store.rs` tests             | 100%   |

- [x] **Stage 5 complete** (pending the author's manual test run)

**Stage 5 notes (done 2026-12-20):**

- Step 1, ported/replaced (all in `store.rs` tests; the old file was already
  deleted in Stage 4, so tests were rewritten against the LMDB store):
  - store round-trip → already covered by the pre-existing `test_persistence`
    (chunks survive a reopen); nothing to port.
  - `test_legacy_version_store_is_reset` → `legacy_db_metadata_version_is_reported_for_reset`:
    writes a `DbMetadata`, rewrites its `version` to 1 in LMDB, reopens and
    asserts `get_db_metadata` reports it verbatim and `version < SCHEMA_VERSION`
    fires. The wipe itself stays in `index/mod.rs` (it owns the fs removal),
    so the test covers the detection half the store is responsible for.
  - `test_compute_hash_matches_fila_hash` → `compute_hash_matches_fila_hash`
    against `demongrep::vectordb::compute_hash`.
  - Bonus: `legacy_file_meta_json_is_removed_on_open` covers Stage 4 step 3's
    cleanup in `new()`.
- Step 2: `check_touch_then_check_again_takes_fast_path` — touch → check →
  assert stored mtime == on-disk mtime (which *is* the fast-path condition,
  so the follow-up check provably cannot hash; no timing spy needed) → check
  again unchanged. The pre-fix code (no mtime refresh) fails this.
- Step 3: `reindex_records_new_chunk_ids_after_update` — v1 indexed with IDs
  (1,2,3), edit → check returns (1,2,3), re-index records (4,5), second edit →
  check returns exactly (4,5), never the old generation; after re-index the
  file is unchanged with no IDs. (Fixed after two manual-run failures: the
  fast path is `mtime && size` at whole-second granularity, and the mtime
  stored at step "re-index records (4,5)" is a *future* timestamp
  (`now+10s`), so the second edit must change the size and bump the mtime a
  clear 5s beyond it — `now+15s` — or the check legitimately reports
  unchanged.)
- `cargo clippy --all-targets` clean (only the pre-existing
  `global_store_migration.rs` warning); `cargo test --lib` 100 passed, 13
  sandbox sysv-semaphore failures — the 9 known ones plus the 4 new LMDB
  tests, all failing solely on `ipc-sysv-sem` in the sandbox. Author must run
  `cargo test -p demongrep` manually to confirm the new tests.

**Verification:** full test suite green; the touch-regression and
stale-ID tests fail against the pre-change code and pass after.
