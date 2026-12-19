# Plan: `fila-hash` — one fingerprinting scheme for the whole workspace

Status: **proposed, not started**. No code has been changed.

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

| Tag | Used by | Replaces |
|---|---|---|
| `fila:file:v1:` | brahm file integrity, dgrep incremental-index meta | brahm raw BLAKE3; dgrep `FileMetaStore::compute_hash` (SHA-256) |
| `fila:chunk:v1:` | dgrep chunk dedup / embedding cache / chunk metadata | dgrep `Chunk::compute_hash` (SHA-256) |
| `fila:sym:v1:` | brahm symbol IDs | brahm `generate_symbol_id` inline BLAKE3 |
| `fila:store:v1:` | dgrep `paths::global_db_path` directory name | `DefaultHasher` over canonical repo path |

## Out of scope / kept as-is

- brahm's policy layer (credential-file skip list, symlink skip, max-size quota) stays in
  `brahm/src/analysis/hasher.rs`; `fila-hash` only hashes.
- The duplicated reindex logic (`FileMetaStore::check_file` vs `VectorStore::check_file_needs_reindex`)
  is *adjacent* duplication; unifying it is a follow-up, not part of this plan.
- `fila-cli` gets no hashing logic of its own; it consumes `dgrep::paths` (and therefore benefits
  automatically from the store-hash change).

---

## Stage 1: Create the `fila-hash` crate

| # | Step | Lines | Done % |
|---|------|-------|--------|
| 1.1 | Add `fila-hash` to workspace `members` | `Cargo.toml:2` | 0% |
| 1.2 | Create `fila-hash/Cargo.toml` with `blake3 = "1.5"` (same version brahm pins); no other deps | — | 0% |
| 1.3 | Implement `hash_bytes`, `hash_file`, `path_id` per API above; `hash_file` uses the streaming loop from `brahm/src/analysis/hasher.rs:16-31` | — | 0% |
| 1.4 | Tests in `fila-hash/tests/`: known vector, streaming-vs-oneshot equivalence (incl. multi-chunk file), domain separation (`fila:file:v1:x` ≠ `fila:chunk:v1:x` for same bytes), path normalization (Windows/Unix separators hash identically), determinism across repeated calls | — | 0% |

**Stage complete when:** `[ ]` `cargo test -p fila-hash` passes and `cargo build --workspace` succeeds.

---

## Stage 2: Migrate brahm to `fila-hash`

| # | Step | Lines | Done % |
|---|------|-------|--------|
| 2.1 | Add `fila-hash` dependency | `brahm/Cargo.toml:19` (replace direct `blake3` dep) | 0% |
| 2.2 | `compute_file_hash` → delegate to `fila_hash::hash_file("fila:file:v1:", path)`; keep the streaming skip/quota policy unchanged | `brahm/src/analysis/hasher.rs:16-31` | 0% |
| 2.3 | `generate_symbol_id` → delegate to `fila_hash::hash_bytes`/`path_id` with `fila:sym:v1:`; keep `sym_` prefix + 16-char truncation and path normalization at the call site (or move normalization into `path_id` and drop the local `replace`) | `brahm/src/symbols/id.rs:11-27` | 0% |
| 2.4 | Rename `FileEntry.hash_blake3` → `content_hash` so the field stops encoding the algorithm; update all writers/readers | `brahm/src/models/mod.rs:106`, `brahm/src/scanner/engine.rs:301`, `brahm/src/analysis/hasher.rs:65`, `brahm/src/reporting/markdown.rs:188`, plus any report/CLI consumers | 0% |
| 2.5 | Update user-facing docs that name BLAKE3 explicitly (README "BLAKE3 attestation" wording stays accurate since BLAKE3 remains the algorithm; verify report footer text) | `brahm/README.md:5,9,16,17`, `brahm/src/reporting/markdown.rs:188` | 0% |
| 2.6 | Update brahm tests for the new field name and the `fila:file:v1:` prefix (hash value changes vs. today's raw BLAKE3 — known vectors must be re-recorded; no persisted brahm data is affected) | `brahm/src/analysis/hasher.rs:89-126`, `brahm/src/symbols/id.rs:33-61` | 0% |

**Stage complete when:** `[ ]` `cargo test -p brahm` passes; `brahm scan` on a fixture repo produces reports with `content_hash` populated.

---

## Stage 3: Migrate dgrep to `fila-hash` (content hashing)

| # | Step | Lines | Done % |
|---|------|-------|--------|
| 3.1 | Add `fila-hash` dependency; remove direct `sha2` dep | `dgrep/Cargo.toml:78` | 0% |
| 3.2 | `FileMetaStore::compute_hash` → `fila_hash::hash_file("fila:file:v1:", path)` (also fixes the whole-file `fs::read`) | `dgrep/src/cache/file_meta.rs:89-95` | 0% |
| 3.3 | Delete the duplicate `VectorStore::compute_file_hash`; have `check_file_needs_reindex`/`update_file` call `fila-hash` (or better, call into `FileMetaStore`'s helper once — minimal change here) | `dgrep/src/vectordb/store.rs:510-516`, call sites at `:543-544`, `:560` | 0% |
| 3.4 | `Chunk::compute_hash` → `fila_hash::hash_bytes("fila:chunk:v1:", content.as_bytes())` | `dgrep/src/chunker/mod.rs:96-101` | 0% |
| 3.5 | Bump `FileMetaStore::CURRENT_VERSION` 1 → 2; on load, if stored version < 2, reset the store (mirror the existing model-change invalidation path) so all SHA-256 digests in `file_meta.json` are discarded | `dgrep/src/cache/file_meta.rs:45`, `:60-79` | 0% |
| 3.6 | LMDB chunk records carry old SHA-256 chunk hashes; since 3.5 forces a full reindex anyway, verify the reindex path rewrites chunk hashes and the embedding cache keys are rebuilt (`EmbeddingCache` is keyed by `chunk.hash`, so a full reindex repopulates it; confirm no stale-key hits can survive a version bump) | `dgrep/src/vectordb/store.rs:80`, `:286`, `:454`; `dgrep/src/embed/cache.rs:29,40,51` | 0% |
| 3.7 | Update dgrep tests that assert hash behavior (dedup, cache hits, reindex) | `dgrep/src/chunker/dedup.rs`, `dgrep/src/embed/cache.rs:335-353`, `dgrep/src/cache/file_meta.rs:219-254` | 0% |

**Stage complete when:** `[ ]` `cargo test -p dgrep` passes; indexing a repo twice skips unchanged files (mtime fast-path + hash confirmation); modifying a file triggers reindex and old chunk deletion.

---

## Stage 4: Migrate dgrep store path hash (`DefaultHasher` removal)

| # | Step | Lines | Done % |
|---|------|-------|--------|
| 4.1 | `global_db_path` → `paths::global_db_path` returns `<stores_root>/<fila_hash::path_id("fila:store:v1:", canonical(repo))>` (first 16 hex chars of the digest keep directory names compact) | `dgrep/src/paths.rs:61-65` | 0% |
| 4.2 | Migration: in `index/mod.rs`, if the new-hash directory is absent, look for an existing store under the old scheme name; if found, rename it (cheap, avoids reindex); otherwise create fresh | `dgrep/src/index/mod.rs:21-22`, `:49` | 0% |
| 4.3 | Update module docs that describe the `DefaultHasher` scheme and its stability caveat | `dgrep/src/paths.rs:13-16` | 0% |
| 4.4 | Update `paths.rs` tests (the `global_db_path_hash_matches_dgrep_scheme` test reproduces the old scheme inline; replace with a `fila-hash` known vector); delete the root-level scratch file `dgrep/test_hash.rs` | `dgrep/src/paths.rs:157-166`, `dgrep/test_hash.rs` | 0% |
| 4.5 | Verify `fila-cli` still works with the new store layout (it relies on `paths.rs` being the single source of truth; no changes expected beyond a smoke test) | `fila-cli/src/` (grep for `global_db_path` consumers) | 0% |

**Stage complete when:** `[ ]` `cargo test -p dgrep` and `cargo test -p fila-cli` pass; an existing global store created with the old scheme is picked up after the rename migration (manual test on a machine with a pre-existing `~/.config/fila/stores`).

---

## Stage 5: Cross-crate consistency and cleanup

| # | Step | Lines | Done % |
|---|------|-------|--------|
| 5.1 | Cross-crate test: same file content hashed via brahm and dgrep paths yields the identical `fila:file:v1:` fingerprint (integration test in `fila-hash/tests/`) | — | 0% |
| 5.2 | Remove now-unused `blake3`/`sha2` direct dependencies from brahm/dgrep manifests (keep only where genuinely needed elsewhere; audit with `cargo tree`) | `brahm/Cargo.toml:19`, `dgrep/Cargo.toml:78` | 0% |
| 5.3 | Update both READMEs to describe the single scheme and the `fila-hash` crate | `brahm/README.md:48`, `dgrep/README.md` | 0% |
| 5.4 | Full workspace verification: `cargo build --workspace && cargo test --workspace && cargo clippy --workspace` | — | 0% |

**Stage complete when:** `[ ]` all workspace tests/clippy pass and `cargo tree` shows `blake3` only under `fila-hash`.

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