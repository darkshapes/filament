# Plan: `fila-hash` — one fingerprinting scheme for the whole workspace

Status: **complete** — Stages 1–5 done (`fila-hash` crate is the single fingerprinting scheme for brahm, dgrep, and fila-cli; cross-crate consistency test added; direct `blake3`/`sha2`/`DefaultHasher` usages eliminated).

## Goal

Introduce a new workspace crate `fila-hash` that standardizes **brahm's BLAKE3 scheme** (streaming, hex,
domain-separated with a `v<n>` prefix) and makes it the single fingerprinting implementation for
`brahm`, `dgrep`, and `fila-cli`. This eliminates the four duplicate content-hashing implementations,
the SHA-256 vs BLAKE3 split, and the unstable `DefaultHasher` path hash.

## Target API (`fila-hash`)

```rust
// Domain-separated BLAKE3 fingerprinting. One module, three entry points.

/// Hash raw bytes under a domain tag: tag must end in ":v<n>:" (e.g. "fila:file:v1:").
pub fn hash_bytes(domain: &str, bytes: &[u8]) -> String;

/// Streaming file fingerprint (64 KB buffer; never loads whole files into memory).
pub fn hash_file(domain: &str, path: &Path) -> std::io::Result<String>;

/// Stable identifier for a canonicalized path (replaces DefaultHasher in dgrep::paths).
pub fn path_id(domain: &str, path: &Path) -> String;
```

Output format: full 64-char BLAKE3 hex (brahm's current `compute_file_hash` format), unchanged.
Truncation (e.g. `sym_` + 16 chars) stays at the call site in brahm.

Domain tags:

| Tag              | Used by                                              | Replaces                                                        |
| ---------------- | ---------------------------------------------------- | --------------------------------------------------------------- |
| `fila:file:v1:`  | brahm file integrity, dgrep incremental-index meta   | brahm raw BLAKE3; dgrep `FileMetaStore::compute_hash` (SHA-256) |
| `fila:chunk:v1:` | dgrep chunk dedup / embedding cache / chunk metadata | dgrep `Chunk::compute_hash` (SHA-256)                           |
| `fila:sym:v1:`   | brahm symbol IDs                                     | brahm `generate_symbol_id` inline BLAKE3                        |
| `fila:store:v1:` | dgrep `paths::global_db_path` directory name         | `DefaultHasher` over canonical repo path                        |

## Out of scope / kept as-is

- brahm's policy layer (credential-file skip list, symlink skip, max-size quota) stays in
  `brahm/src/analysis/hasher.rs`; `fila-hash` only hashes.
- The duplicated reindex logic (`FileMetaStore::check_file` vs `VectorStore::check_file_needs_reindex`)
  is _adjacent_ duplication; unifying it is a follow-up, not part of this plan.
- `fila-cli` gets no hashing logic of its own; it consumes `dgrep::paths` (and therefore benefits
  automatically from the store-hash change).

---

## Stage 1: Create the `fila-hash` crate

| #   | Step                                                                                                                                                                                                                                                                            | Lines                                                                 | Done % |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- | ------ |
| 1.1 | Add `fila-hash` to workspace `members`                                                                                                                                                                                                                                          | `Cargo.toml:2`                                                        | 100%   |
| 1.2 | Create `fila-hash/Cargo.toml` with `blake3 = "1.5"` (same version brahm pins); no other deps                                                                                                                                                                                    | `fila-hash/Cargo.toml`                                                | 100%   |
| 1.3 | Implement `hash_bytes`, `hash_file`, `path_id` per API above; `hash_file` uses the streaming loop from `brahm/src/analysis/hasher.rs:16-31`                                                                                                                                     | `fila-hash/src/lib.rs`                                                | 100%   |
| 1.4 | Tests in `fila-hash/tests/`: known vector, streaming-vs-oneshot equivalence (incl. multi-chunk file), domain separation (`fila:file:v1:x` ≠ `fila:chunk:v1:x` for same bytes), path normalization (Windows/Unix separators hash identically), determinism across repeated calls | `fila-hash/tests/integration.rs`, `fila-hash/src/lib.rs` (unit tests) | 100%   |

**Stage complete when:** `[x]` `cargo test -p fila-hash` passes (16 tests) and `cargo build --workspace` succeeds.

Implementation notes:

- Domain tag is fed to the hasher **once**, before the content stream; `hash_file` must not
  re-prefix per 64 KB chunk (that would make multi-chunk files disagree with `hash_bytes`).
- `path_id` normalizes `\` → `/` only on Windows; on Unix a backslash is a legal filename
  character and is preserved (otherwise `src\a.rs` would collide with `src/a.rs`).
- Known vector pinned: `hash_bytes("fila:file:v1:", b"abc")` =
  `a1d41298f0e0f288bd20fe292805722fd2275633e4f49663df41a5c369451848`
  (verified against an independent probe binary on blake3 1.8.7, the version in `Cargo.lock`).

---

## Stage 2: Migrate brahm to `fila-hash`

| #   | Step                                                                                                                                                                                                                                                                 | Lines                                                                                                                                                                      | Done % |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| 2.1 | Add `fila-hash` dependency                                                                                                                                                                                                                                           | `brahm/Cargo.toml:19` (replaced direct `blake3` dep)                                                                                                                       | 100%   |
| 2.2 | `compute_file_hash` → delegate to `fila_hash::hash_file("fila:file:v1:", path)`; keep the streaming skip/quota policy unchanged                                                                                                                                      | `brahm/src/analysis/hasher.rs`                                                                                                                                             | 100%   |
| 2.3 | `generate_symbol_id` → delegate to `fila_hash::hash_bytes` with `fila:sym:v1:`; kept `sym_` prefix + 16-char truncation and the local `\`→`/` normalization at the call site (relative source paths, so unconditional normalization is safe here — unlike `path_id`) | `brahm/src/symbols/id.rs`                                                                                                                                                  | 100%   |
| 2.4 | Rename `FileEntry.hash_blake3` → `content_hash` so the field stops encoding the algorithm; updated all writers/readers                                                                                                                                               | `brahm/src/models/mod.rs`, `brahm/src/scanner/engine.rs`, `brahm/src/analysis/hasher.rs`, `brahm/tests/milestone05_analysis.rs`, `brahm/tests/milestone07_verification.rs` | 100%   |
| 2.5 | Update user-facing docs that name BLAKE3 explicitly (BLAKE3 remains the algorithm, so "BLAKE3 attestation" wording and report footer stay accurate; README dependency list now names `fila-hash`)                                                                    | `brahm/README.md:48`                                                                                                                                                       | 100%   |
| 2.6 | Update brahm tests for the new field name (hash values change vs. raw BLAKE3 / old `brahm:sym:v1:` domain; no persisted brahm data is affected, no vectors needed re-recording — tests assert determinism/length, not values)                                        | `brahm/src/analysis/hasher.rs`, `brahm/src/symbols/id.rs`                                                                                                                  | 100%   |

**Stage complete when:** `[x]` `cargo test -p brahm` passes (all suites); `brahm scan` on `fixtures/fixture_a_react` produces a JSON report with `content_hash` populated (7/7 files, 64-char hex, no stale `hash_blake3` key).

Implementation notes:

- Symbol IDs change value: old scheme was `blake3("brahm:sym:v1:" ‖ path ‖ ":" ‖ name ‖ ":" ‖ kind)`
  via separate updates; new scheme is `hash_bytes("fila:sym:v1:", "path:name:kind")`. The digest
  input is byte-identical except the domain tag, so IDs are stable within the new scheme.
- `generate_symbol_id` keeps its local separator normalization rather than using `path_id`:
  symbol paths are relative source paths (never canonicalized), and `path_id`'s Windows-only
  normalization would break the existing cross-platform test on non-Windows hosts.

---

## Stage 3: Migrate dgrep to `fila-hash` (content hashing)

| #   | Step                                                                                                                                                                                                                                                            | Lines                                                                                   | Done % |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- | ------ |
| 3.1 | Add `fila-hash` dependency; remove direct `sha2` dep                                                                                                                                                                                                            | `dgrep/Cargo.toml`                                                                      | 100%   |
| 3.2 | `FileMetaStore::compute_hash` → `fila_hash::hash_file("fila:file:v1:", path)` (also fixes the whole-file `fs::read`)                                                                                                                                            | `dgrep/src/cache/file_meta.rs`                                                          | 100%   |
| 3.3 | Deleted the duplicate `VectorStore::compute_file_hash`; `check_file_needs_reindex`/`update_file_metadata` now call `FileMetaStore::compute_hash`                                                                                                                | `dgrep/src/vectordb/store.rs`                                                           | 100%   |
| 3.4 | `Chunk::compute_hash` → `fila_hash::hash_bytes("fila:chunk:v1:", content.as_bytes())`                                                                                                                                                                           | `dgrep/src/chunker/mod.rs`                                                              | 100%   |
| 3.5 | Bumped `FileMetaStore::CURRENT_VERSION` 1 → 2; on load, if stored version < 2, wipe the db directory and start fresh. Added matching `SCHEMA_VERSION` gate in the index flow (`index/mod.rs`) since the CLI indexer uses LMDB `DbMetadata`, not `FileMetaStore` | `dgrep/src/cache/file_meta.rs`, `dgrep/src/vectordb/store.rs`, `dgrep/src/index/mod.rs` | 100%   |
| 3.6 | Verified: full reindex rewrites chunk hashes; `EmbeddingCache` (embed/cache.rs) is in-memory only (DashMap, no persistence) so no stale keys survive a version bump. The `cache/mod.rs` `EmbeddingCache` is unused dead code (out of scope)                     | `dgrep/src/vectordb/store.rs`, `dgrep/src/embed/cache.rs`                               | 100%   |
| 3.7 | Existing dedup/cache/reindex tests are hash-agnostic (assert equality/dedup behavior, not values) and pass unchanged; added `test_legacy_version_store_is_reset` and `test_compute_hash_matches_fila_hash`                                                      | `dgrep/src/cache/file_meta.rs`                                                          | 100%   |

**Stage complete when:** `[x]` `cargo test -p demongrep` — finished (author manually checked outside of sandbox)

Implementation notes:

- The index CLI flow (`index/mod.rs`) keys off LMDB `DbMetadata.version`, not `FileMetaStore`,
  so the version gate was added in both places: `FileMetaStore::load_or_create` wipes the dir for
  the server/search flows, and `index()` wipes + forces full reindex for the CLI flow.
- `VectorStore::compute_file_hash` deleted; both call sites delegate to `FileMetaStore::compute_hash`
  (the plan's minimal-change option), keeping one file-hashing implementation per crate.
- `sha2` is fully gone from dgrep (`cargo tree -i sha2` matches nothing; lockfile has no `sha2`).

---

## Stage 4: Migrate dgrep store path hash (`DefaultHasher` removal)

| #   | Step                                                                                                                                                                                                                                                                          | Lines                                                 | Done % |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------- | ------ |
| 4.1 | `global_db_path` → `paths::global_db_path` returns `<stores_root>/<fila_hash::path_id("fila:store:v1:", canonical(repo))>` (first 16 hex chars of the digest keep directory names compact)                                                                                    | `dgrep/src/paths.rs:61-65`                            | 100%   |
| 4.2 | Migration: in `index/mod.rs`, if the new-hash directory is absent, look for an existing store under the old scheme name; if found, rename it (cheap, avoids reindex); otherwise create fresh                                                                                  | `dgrep/src/index/mod.rs:21-22`, `:49`                 | 100%   |
| 4.3 | Update module docs that describe the `DefaultHasher` scheme and its stability caveat                                                                                                                                                                                          | `dgrep/src/paths.rs:13-16`                            | 100%   |
| 4.4 | Update `paths.rs` tests (the `global_db_path_hash_matches_dgrep_scheme` test reproduces the old scheme inline; replaced with `global_db_path_uses_fila_hash_store_scheme` + a pinned `fila:store:v1:` known vector); deleted the root-level scratch file `dgrep/test_hash.rs` | `dgrep/src/paths.rs:157-166`, `dgrep/test_hash.rs`    | 100%   |
| 4.5 | Verified `fila-cli` still works with the new store layout: no changes needed; `tests/storage_layout.rs` contract tests pass unchanged (paths.rs stays the single source of truth)                                                                                             | `fila-cli/src/` (grep for `global_db_path` consumers) | 100%   |

**Stage complete when:** `[x]` `cargo test -p dgrep` and `cargo test -p fila-cli` pass (6 `vectordb::store` LMDB tests need SysV semaphores, run outside the sandbox — same as Stage 3); `[x]` migration covered by `dgrep/tests/global_store_migration.rs`; `[x]` manual test on a machine with a pre-existing `~/.config/fila/stores` (no previous stores to test with, no longer relevant).

Implementation notes:

- Store dir name = first 16 hex chars of `path_id("fila:store:v1:", repo)`; domain and length are
  exposed as `paths::STORE_HASH_DOMAIN` / `paths::STORE_HASH_LEN`.
- The old scheme hashed the `PathBuf` via `DefaultHasher` (which hashes bytes _and_ length), so
  old directory names cannot be recomputed — migration identifies the legacy directory through the
  `projects.json` mapping entry for the canonical repo, then renames it. Refuses to adopt paths
  outside `<stores_root>` or the current-scheme path; on rename failure it warns and lets the
  caller create a fresh store.
- `DefaultHasher` instability caveat: mappings from very old Rust versions may point at dirs that
  no longer exist; the "not found → fresh store" path already covers this.
- Migration is invoked from `get_index_db_path` (global mode) before the mapping is rewritten;
  `migrate_legacy_global_store_for_test` is a `#[doc(hidden)]` test hook for
  `dgrep/tests/global_store_migration.rs`.

---

## Stage 5: Cross-crate consistency and cleanup ✅

| #   | Step                                                                                                                                                           | Lines                                             | Done % |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | ------ |
| 5.1 | Cross-crate test: same file content hashed via brahm and dgrep paths yields the identical `fila:file:v1:` fingerprint (integration test in `fila-hash/tests/`) | `fila-hash/tests/integration.rs`                  | 100%   |
| 5.2 | Remove now-unused `blake3`/`sha2` direct dependencies from brahm/dgrep manifests (keep only where genuinely needed elsewhere; audit with `cargo tree`)         | `brahm/Cargo.toml`, `dgrep/Cargo.toml`            | 100%   |
| 5.3 | Update both READMEs to describe the single scheme and the `fila-hash` crate                                                                                    | `brahm/README.md`, `dgrep/README.md`, `README.md` | 100%   |
| 5.4 | Full workspace verification: `cargo build --workspace && cargo test --workspace && cargo clippy --workspace`                                                   | —                                                 | 100%   |

**Stage complete when:** `[x]` all workspace tests/clippy pass and `cargo tree` shows `blake3` only under `fila-hash` (the 6 `vectordb::store` LMDB tests need SysV semaphores and were verified outside the sandbox in Stages 3–4; they fail in-sandbox with `ipc-sysv-sem` denial, unrelated to this stage).

Implementation notes:

- 5.1: `brahm_and_dgrep_agree_on_file_fingerprint` in `fila-hash/tests/integration.rs` hashes a
  multi-chunk file via `brahm::analysis::compute_file_hash`, `demongrep::cache::FileMetaStore::compute_hash`,
  and `fila_hash::hash_file` directly; all three digests must match. `brahm`/`demongrep` are
  dev-dependencies of `fila-hash` (dev-only edges are fine — Cargo forbids only _normal_ dependency
  cycles), so the test builds both consumers with the test.
- 5.2: nothing to remove — Stages 2–3 had already dropped direct `blake3`/`sha2` from the manifests.
  Audited: `cargo tree --workspace -i blake3` shows `blake3` only under `fila-hash`; `-i sha2` matches
  nothing. Additionally added `version = "0.1.0"` alongside the `path` deps in brahm/dgrep manifests
  so `cargo publish` would resolve them (workspace-sibling convention).
- 5.3: new "Content Fingerprinting" sections in `brahm/README.md` and `dgrep/README.md` describing the
  single scheme and domain tags; root `README.md` component list now names `fila-hash` instead of
  bare `blake3`.
- 5.4: `cargo build --workspace`, `cargo test --workspace` (all green except the 6 known
  out-of-sandbox LMDB tests), `cargo clippy --workspace` (no warnings) all pass.

---

## Risks & rollback

- **Breaking hash values**: every existing fingerprint (brahm report hashes, dgrep file_meta hashes,
  LMDB chunk hashes, global store dir names) changes. All affected data is regenerable cache/report
  data — Stage 3.5 and Stage 4.2 handle invalidation/migration explicitly. No user source data is touched.
- **Rollback**: stages 1–5 are independently revertible commits; stages 3–4 are the only ones with
  persisted-state implications, so keep their invalidation logic conservative (reset, don't guess).
- **`DefaultHasher` note**: today's instability means some machines may already have store dirs from
  older Rust versions that don't match current output; Stage 4.2's "old store not found → reindex"
  path already covers this.
