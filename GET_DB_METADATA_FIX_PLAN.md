# Plan: Fix `get_db_metadata` to report the stored model faithfully

Follow-up detour from Stage 3 of `DEDUP_FILE_META_PLAN.md` (approved by the
author 2026-12-20 before the server migration began).

## Problem

`VectorStore::get_db_metadata(model, dims)` in `src/vectordb/store.rs` takes
the current model's name/dims as arguments — which a pure "what is stored?"
lookup should not need. On a model/dimension mismatch it returned a *freshly
built* `DbMetadata` carrying the **requested** model instead of the **stored**
one. Consequences:

- The caller in `search/mod.rs` (`sync_database`, Stage 2) compares the result
  against the requested model to decide whether to wipe and re-index. The
  comparison could never detect a mismatch, so wipe-on-model-change was dead
  code: `search --sync` against a DB built by a different model kept the old
  chunks and searched across mixed embeddings.
- `index/mod.rs` has the same comparison for its model-change guard.

## Fix

| #   | Step                                                                                                                                                                                                                       | Done % |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| 1   | `get_db_metadata(&self) -> Result<Option<DbMetadata>>`: return exactly what is in the `db_metadata` named DB, or `None` for a new DB. No arguments, no synthesis.                                                                | 100%   |
| 2   | Add `DbMetadata::is_current(&self, model_name: &str, dimensions: usize) -> bool` as the single comparison helper (model name + dims).                                                                                          | 100%   |
| 3   | Update callers to `get_db_metadata()?` + `is_current` → wipe and reopen: `index/mod.rs` (model-change guard + legacy-version wipe), `search/mod.rs` (`sync_database`); server `initial_index` gets the check in Stage 3.           | 100%   |
| 4   | Regression test: save metadata for model A, reopen the store, `get_db_metadata()` still reports A and `is_current(B, …)` is false.                                                                                             | 100%   |

- [x] **Fix complete**

**Fix notes (done 2026-12-20):**

- `get_db_metadata()` is now argument-free and returns `Option<DbMetadata>`;
  `None` means "no metadata stored yet". Callers pattern-match `Some` and
  compare via `is_current`.
- `index/mod.rs`: both the model-change guard and the legacy-schema wipe now
  run only when metadata is actually stored (`Some`); a new DB falls through
  to a normal first index (unchanged behavior, previously the synthesized
  metadata compared equal anyway).
- `search/mod.rs`: the wipe branch is live again and its message now reports
  the real old model name.
- Regression test `db_metadata_reports_stored_model_faithfully` (LMDB —
  run manually outside the sandbox with the other store tests).
- `cargo test --lib`: 103 passed; only the 9 known sandbox
  sysv-semaphore failures (8 pre-existing + the new LMDB test).

## Notes

- `None` (new DB) means "nothing stored yet" — callers treat it as no
  mismatch; `initial_index` writes fresh `DbMetadata` with `mark_full_index`.
- The test is an LMDB test: run manually outside the sandbox (sysv
  semaphores), like the other store integration tests.
- Stage 2's wipe logic in `sync_database` becomes live again with this fix;
  its behavior is unchanged otherwise.

**Verification:** `cargo test -p demongrep` — the new test fails on the old
`get_db_metadata` (mismatch reported as match) and passes after; existing
store tests unchanged.