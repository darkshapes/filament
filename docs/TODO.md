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

- ~: fila CLI: restructure `fila index`(and`fila model`) into subcommand groups mirroring `fila config`—`init --force`(confirm wipe+reindex),`show` (stats); bare command shows -help. Explicitly notate the CLI schema; document alongside schema-surfacing
- +: surface schema versions in relevant locations, then consolidate schemas/contract to config.rs module(s)
- +: add EmbeddingGemma300M via fastembed support /// Quantized (4-bit) onnx-community/embeddinggemma-300m-ONNX
- +: cache tree-sitter parser
- +: integrate 'calling' feature into library
- - Apply "Keep the project license information in the header of `fila-...` Rust files" `// SPDX-License-Identifier: MPL-2.0 AND LicenseRef-Commons-Clause-License-Condition-1.0`

## Medium Priority

- ~: organize: modularize out provider architecture
- ~: regression test for the uncommitted-opening EINVAL (`dgrep/src/vectordb/store.rs:open_sub_dbs`, heed#183): one `ReadStore` serving several reads, plus an assertion that a real index is never reported "not built". heed's own test is a crate-internal `#[test]` covering only its `Env` contract, so it cannot be reused and would not see our call site
- +: database self maintenance, vector re-indexing, drop orphan chunks
- +: granular model refusal embedding? vs prefix version efuses an index whose provider/model/fingerprint/dimensions disagree with the active config.
- +: store project-relative storage_key for portable DBs. instead of canonicalizing paths at walk time
- +: tree sitter expansions:`grahm` go, java, c#, php, ruby,swift, kotlin, jupyter, JSON, YAML, md, Dart, Protobuf, `dgrep` jupyter, JSON, YAML, md, Dart, Protobuf (Language::Jupyter)
- +: find_identifier helper (resolves Foo::bar, destructors), C++ template_declaration unwrapping, record_declaration support in Java/C#, interface/type-alias splitting in Go.

## Low Priority

- ~: regression test for the uncommitted-opening EINVAL (`dgrep/src/vectordb/store.rs:open_sub_dbs`, heed#183): one `ReadStore` serving several reads, plus an assertion that a real index is never reported "not built". heed's own test is a crate-internal `#[test]` covering only its `Env` contract, so it cannot be reused and would not see our call site
- ~: line-range → graph-node resolution has edge cases (multi-file symbols, generated code, macro expansion)
- ~: explore parallelize/concurrency/async embedding for `dgrep` and `grahm`, `rayon`, thread pool, batching `DGREP_BATCH_SIZE,
- +: recursive bench/eval improvement loop
- +: color search results, html server highlighting?
- +: review anvil methodology for optimization ideas

## Completed

- ~~align dgrep println to info_print and --quiet: `dgrep::index::index` (~120) and `daemon/mod.rs` (~12) println! output is ungated by the quiet contract; gate before any fila-cli wiring of those entry points~~
  ~~- do not silently erase databases~~
  ~~- dgrep embedding: Local ONNX has no retry in either; B .unwrap()s mutex poison~~
  ~~- dgrep embedding: Local models have no truncation in either codebase. max_input_bytes (default 24000) applies to the remote path only~~
  ~~- `sync` never writes `db_metadata` (`dgrep/src/sync/mod.rs`), so sync-built stores carry no model record and `sync`'s "model changed → wipe and re-index" check silently no-ops on them; switching models would reuse incompatible embeddings~~
- ~~dgrep: remove the unwired `tensorrt` feature from `dgrep/Cargo.toml` (no EP registration path exists; see `.plans/execution-providers.md`)~~
- ~~ChunkDeduplicator has zero non-test callers in either repo. Real dedup in practice is the embedding cache keyed on the same chunk.hash.~~
- ~~fila-syntax's ParseOptions::with_max_file_size exists and is unused. No file-size guard in either codebase, despite fila-syntax::ParseOptions::with_max_file_size being implemented and unused~~
- ~~Dead code: dedup.rs (both), tree_sitter.rs (both, private with zero references)~~
- ~~enable ort execution providers~~
- ~~context_lines silently discarded on the Chunker trait path — chunk_file() rebuilds a SemanticChunker from three args, resetting it to 3 and semantic.rs:108-112 uses next_start = chunk.end_line. Because start_line is a 0-based row and end_line = row+1, [start..end] is exactly the chunk's own lines. line_count() = end - start (mod.rs:109) gives the true count. internally consistent.~~
- ~~GapTracker::mark_covered off-by-one in both (A semantic.rs:677, B semantic.rs:334). ..= covers the exclusive end_position().row, so the last line of a file-ending definition is spuriously suppressed from gap output.~~
- ~~split_if_needed line attribution is wrong in both (A semantic.rs:591-594, B semantic.rs:249-252, identical code). Parts advance by stride, not by lines actually consumed, and an exclusive end is added to a start that is inclusive-based. Shared latent bug, not a regression. test_chunk_splitting never asserts line numbers.~~
- ~~stride underflow panic in the dead tree_sitter.rs fallback: (max_chunk_lines - overlap_lines).max(1) panics before .max(1) can save it if overlap_lines > max_chunk_lines. Same expression in both, and in semantic.rs fallbacks.~~
- ~~uses return on utf8_text failure (semantic.rs:158), should use continue — this is a behavioural fix: in recursive form, return aborts the entire subtree walk for that node, so an undecodable definition node silently drops all its nested children.~~
- ~~return on utf8_text failure aborts the whole subtree walk, silently dropping nested children; consider using continue.~~
- ~~chain search commands into each other~~
- ~~agent SKILL.md file instruct `fila` command usage OR consider CLI option~~
- ~~Finish renaming`demongrep` to `dgrep` and `brahm` to `grahm`~~
- ~~prune `grahm/.dockerignore` and inert fixture manifests/credentials~~
- ~~migrate paths to `fila-cli` and reduce hermetic test complexity~~
- ~~consolidate toml, anyhow, dirs, tokio, toml_edit~~
- ~~consolidate tree-sitter support between grahm and dgrep in `fila-syntax`~~
- ~~dedup reindex check: `FileMetaStore::check_file` and `VectorStore::check_file_needs_reindex` are the same two-level mtime/size/hash check against two backends~~
- ~~trim dgrep- benchmarks, examples, mcp, server? `RUST_LOG`?~~
- ~~trim grahm- reports, fixtures, docker?~~
- ~~Move select configuration options to fila.toml~~
- ~~Merge shared deps into fila-core where possible~~
- ~~consolidate all file fingerprint hash to BLAKE3 standard used in `grahm` through new `fila-hash` crate~~
- ~~grahm binary and dgrep binary should not publish alongside `fila`~~

## Skipped

~~- wire the dgrep `watch` daemon (`daemon::`, `watch::`) into `fila` subcommands; decide feature pass-through vs default~~ piping and lazy index++
~~ - an idle-shutdown policy (e.g. auto shutdown after 15 min?) ~~ server removed
~~ - collapse the `watch` feature (daemon) and scan options into a command?~~ lazy index++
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
