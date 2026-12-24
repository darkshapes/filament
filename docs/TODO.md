---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Kanban issue and todo list
---

# TODO

> [!IMPORTANT]
>
> Through 2026 it is safe to assume current usage of this software is zero. Resultingly, breaking changes, strong DRY enforcement, and deprecated code pruning practices are **important and desirable** until requirements are met.

## High Priority

- enable ort execution providers
- surface schema versions in relevant locations
- switch fastembed out for gpu support library (as above) and modern models if fastembed directml is windows only
- integrate 'calling' feature into library

## Medium Priority

- recursive bench/eval improvement loop
- collapse the `watch` feature (daemon) and scan options into a command?
- line-range → graph-node resolution has edge cases (multi-file symbols, generated code, macro expansion)
- dgrep: remove the unwired `tensorrt` feature from `dgrep/Cargo.toml` (no EP registration path exists; see `.plans/execution-providers.md`)
- dgrep's `output::set_quiet` is global (`dgrep/src/output.rs:11`); `fila-cli` must not depend on it. review this
- `sync` never writes `db_metadata` (`dgrep/src/sync/mod.rs`), so sync-built stores carry no model record and `sync`'s "model changed → wipe and re-index" check silently no-ops on them; switching models would reuse incompatible embeddings
- regression test for the uncommitted-opening EINVAL (`dgrep/src/vectordb/store.rs:open_sub_dbs`, heed#183): one `ReadStore` serving several reads, plus an assertion that a real index is never reported "not built". heed's own test is a crate-internal `#[test]` covering only its `Env` contract, so it cannot be reused and would not see our call site
- grahm reports are repo-level (summary), dgrep results are chunk-level, artifact must not blur which layer each
  field came from. `fila report` keeps the layers separate within one document. mind the drift
  - parallelization or concurrency or async of `dgrep` and `grahm`?
- review anvil methodology for optimization ideas

## Low Priority

1 - wire the dgrep `watch` daemon (`daemon::`, `watch::`) into `fila` subcommands; decide feature pass-through vs default, and an idle-shutdown policy (e.g. auto shutdown after 15 min?)
2 - tree sitter expansion: go, java, c#, php, ruby,swift, kotlin
3 - color search results, html server highlighting?
4 - parallelize embedding, `rayon`, thread pool, batching `DGREP_BATCH_SIZE,
5 - database self maintenance, vector re-indexing, drop orphan chunks

## Completed

- ~~grahm binary and dgrep binary should not publish alongside `fila`~~
- ~~consolidate all file fingerprint hash to BLAKE3 standard used in `grahm` through new `fila-hash` crate~~
- ~~Merge shared deps into fila-core where possible~~
- ~~Move select configuration options to fila.toml~~
- ~~trim grahm- reports, fixtures, docker?~~
- ~~trim dgrep- benchmarks, examples, mcp, server? `RUST_LOG`?~~
- ~~dedup reindex check: `FileMetaStore::check_file` and `VectorStore::check_file_needs_reindex` are the same two-level mtime/size/hash check against two backends~~
- ~~consolidate tree-sitter support between grahm and dgrep in `fila-syntax`~~
- ~~consolidate toml, anyhow, dirs, tokio, toml_edit~~
- ~~migrate paths to `fila-cli` and reduce hermetic test complexity~~
- ~~prune `grahm/.dockerignore` and inert fixture manifests/credentials~~
- ~~Finish renaming`demongrep` to `dgrep` and `brahm` to `grahm`~~
- ~~agent SKILL.md file instruct `fila` command usage OR consider CLI option~~
- ~~chain search commands into each other~~

## Skipped

~~- collapse --expand into fila search, use --narrow to reduce hit count for lateral step after semantic search~~ solved by piping commands

<!--
- https://github.com/rustic-ai/uni-xervo/
- https://github.com/protortyp/rerank-mini
- https://github.com/beir-cellar/beir
- https://github.com/facebookresearch/faiss
- https://github.com/lightonai/fastkmeans-rs
- https://github.com/homevision/rs-scout
- https://github.com/joe32140/fast-plaid/
- https://github.com/torunf/CodeSearch
- https://github.com/pykeio/ort
- https://github.com/EthicalML/awesome-production-machine-learning -->
