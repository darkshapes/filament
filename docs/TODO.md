---
language:
  - en
library_name: filament
license_name: blessing
description: Kanban issue and todo list
---

# TODO

> [!NOTE]
> Through 2026 it is safe to assume current usage of this software is zero. Resultingly, breaking changes, strong DRY enforcement, and deprecated code pruning practices are **important and desirable** until requirements are met.

## Issue Priority

| [*Urgency*]ﾠﾠﾠﾠﾠﾠﾠﾠﾠﾠﾠﾠ[*Impact*] | High - Universal | Medium - Many | Low - 1 Person |
| --------------------------------- | ---------------- | ------------- | -------------- |
| High - Blocking                   | Critical         | High          | Moderate       |
| Med - Workaround                  | High             | Moderate      | Low            |
| Low - Inconvenient                | Moderate         | Low           | Low            |

> [!IMPORTANT]
> The symbols + ~ and - indate code addition `+`, refactor `~`, or removal `-` changes.
> Prefer - ➝ ~ ➝ + changes in descending desirability.

## High Priority

- +: add `--filter-test` to `fila report` and `fila search`
- ~:`index show -p` `report show -p` uses search's `--path` argument, to be targeted at a specific index to show information, m search -p should use the target folder's database and model, and attempt to create one in the root folder there if none exists
- +: adapt file structure/external dependency from README.md into expanded fact verified from cargo and directory snippet for README.md
- -: remove VFS sysinfo call on search
- ~: address ambiguity with what happens with -u and -p
- +: serde dump json schema
- ~: prepare_text clean_docstring diverges: unwraps whole-string """…"""; no test asserts non-unwrap
- +: sequences : command patterns in SKILL.md
- ~: trace direct calls from syntax trees, direct dependents and distances in trace, exclude containment edge (already done?)
- ~: misses calls inside useEffect, .map(), and event handlers. const handler = handlers[event.type] handler(), local handlers only match related functions, treats TypeScript path aliases like @/lib/auth as external packages, keep namespace imports linked,
- ~: processing inconsistency, related free functions and unrelated methods attribution, l:

```function login() {
  validatePassword()
  }

```

function logout() {
clearSession()
}

```
- +: Follow object values only when they lead to inline callbacks
- +: helpers, methods and generator tracing
- +: separate callback-only calls

## Medium Priority

- +: --filter-lang argument
- +: strengthen multi-repo support
- +: cross-repo call tracking
- +: `fila model select` switch models
- +: regression test for the uncommitted-opening EINVAL (`dgrep/src/vectordb/store.rs:open_sub_dbs`, heed#183): one `ReadStore` serving several reads, plus an assertion that a real index is never reported "not built". heed's own test is a crate-internal `#[test]` covering only its `Env` contract, so it cannot be reused and would not see our call site
- +: strengthen `--via` test fixtures: fixture_d_mixed lacks a seed with both an imports-reachable and a calls-only dependent (and fnA has no outgoing symbol-level imports edges), so via-filter tests only prove drops, not keeps-and-drops (.plans/trace-via-filter.md Stage 3)
- +:`search` and `report` share one stdin mechanics pattern, so any `fila` JSON document composes through any chain
- +: grahm scanner honors `.filaignore` (not gitignore): swap raw `WalkDir` for the `ignore` crate walker with only the custom ignore file, matching dgrep's `FileWalker` so both pipelines scan the same file set; document the design intention in `docs/CONFIG.md`
- +: cache tree-sitter parser
- +: cache the grahm bundle (JoinedIndex) with moka, keyed on repo path + scan fingerprint, to cut `trace` latency; today every trace re-runs the full Stage 01+02 pipeline
- +: store project-relative storage_key for portable DBs. instead of canonicalizing paths at walk time
- +: find_identifier helper (resolves Foo::bar, destructors), C++ template_declaration unwrapping, record_declaration support in Java/C#, interface/type-alias splitting in Go.
- +: module-path qualification for python/ts/js/go/java symbol extractors (rust done: file stem seeds the scope); needed before qualified call sites resolve in those languages

## Low Priority

- +: tree sitter expansions:`grahm` go, java, c#, php, ruby,swift, kotlin, jupyter, JSON, YAML, md, Dart, Protobuf, `dgrep` jupyter, JSON, YAML, md, Dart, Protobuf (Language::Jupyter)
- +: database self maintenance, vector re-indexing, drop orphan chunks
- ~: line-range → graph-node resolution has edge cases (multi-file symbols, generated code, macro expansion)
- +: recursive bench/eval improvement loop
- +: color search results, html server highlighting?
- +: review anvil methodology for optimization ideas
- +: interactive graph
- +: line of code count in report, mermaid diagram of dependencies

## Completed

- ~~+: `fila report` gains `--filter-path`/`--filter-glob` (search argument pattern: prefix + OR'd globset, AND'd, compiled before scan); filters narrow the grahm report — files, directories, statistics, languages, and the derived architecture (`grahm_filter::filter_report`); `-i, --ignore` and `ScanRequest::exclude` removed; unit + guard + E2E tests; docs regen (.plans/report-filter-flags.md)~~
- ~~+: `fila model show -l/--locate` prints the cache location (text: bare path; json: `{"cache_dir": …}` via `model_locate_json`), short-circuits before `model::list`; `fila model path` removed with a removal-guard test; locate text/json + key-set contract tests; docs regen (.plans/model-show-locate.md)~~
- ~~move inline `#[cfg(test)] mod tests` blocks out of the 28 `.rs` files over 200 lines into matching test modules (crate-internal cases need a `#[path]`-included file under the same dir, not the integration `tests/` dir); largest offenders: `dgrep/src/vectordb/store.rs` (1394), `dgrep/src/chunker/extractor.rs` (1372), `dgrep/src/index/mod.rs` (1061), `fila-cli/src/unify/mod.rs` (940), `fila-cli/src/config.rs` (903)~~
- ~~+: `index show` prints database model used: `StatsProducts.model` from the index metadata's resolved `ModelType::short_name`; text `Model:` line + `model` JSON key in the standalone index document and the report's index section; `DOCUMENT_SCHEMA_VERSION` 5 → 6; `stats_document_pins_key_sets` contract test; docs regen (.plans/index-show-model.md)~~
- ~~+: `search --filter-glob`: repeatable glob allowlist (`globset`) applied after `--filter-path` and before the `max_results` take; bad pattern errors before any model work; unit tests (tests/internal/dgrep_tests.rs) + CLI guard test; docs regen (.plans/search-filter-glob.md)~~
- ~~+: identify tree-sitter language support in both dgrep and grahm: `docs-gen/ref/languages.md` corrected, machine-derived `languages` fact from `LanguageId` (+ dgrep line-based extras) injected into README.md and SKILL.md via markers (.plans/languages-docs.md)~~
- ~~`search --graph-only`: exact symbol-name lookup + blast traversal, no embedding/vector search; reuses JoinedIndex/get_by_name/blast_radius_with_kinds; traversal core extracted as TraceQuery::trace_seeds, no second copy; guards reject missing --blast/--narrow/blank query; contract + integration tests on fixture_d_mixed; docs regenerated (.plans/search-graph-only.md)~~
- ~~`fila report` carries the effective configuration: a trailing `config` section in the report JSON and a `Configuration` block in the text report, mirroring the existing `Index Statistics` section; one builder (`config_body_json`) feeds both `config show` and the report, `config_file` is null with `default` sources when no `fila.toml` exists; `DOCUMENT_SCHEMA_VERSION` 4 → 5; contract tests pin the section key set and its lockstep with `config show` (.plans/report-config-section.md)~~
- ~~fold `trace` into `search` (`--blast --depth --via --seed-entry`), drop `-x` expand and `--attached`; 1,028 LOC removed, 412 added; seam closed at the type level (`TraceQuery::trace`, `attached.rs`, `SymbolRef`, `Neighbor`, `ExpandedHit`, `HitContext`, `FileRef`, `siblings_by_parent` all gone); `DOCUMENT_SCHEMA_VERSION` 3 → 4; `--via`/`--depth` validated before the index opens; E2E confirmed by author on `search "embed" --blast` (.plans/fold-trace-into-search.md)~~
- ~~move all tests from .rs files larger than 200 lines to relevant test folders~~
- ~~test relocation: 4,521 inline test lines moved out of 28 source files >200 lines; public-API tests to `<crate>/tests/` (fila-cli config, fila-syntax parse/language), crate-internal `*_tests.rs` to `<crate>/tests/internal/` via `#[path]` includes (subdir keeps cargo from auto-discovering them as standalone integration binaries); audit clean, fmt/clippy green, contract.rs banner-rule assertions relaxed to match render.rs (.plans/test-relocation.md)~~
- ~~search banner single-line: `search_text` header is `"query" (N results) :` (was title + `=` rule + `Query:` + `Found N results`), `expanded_search_text` is `(N results) :`; pure `search_text_value`/`expanded_search_text_value` extracted, contract tests pin the shape (.plans/search-header-single-line.md)~~
- ~~SPDX `blessing` headers on line 1 of all 47 .rs files in fila-cli, fila-hash, fila-syntax (src+tests) and docs-gen; CONTRIBUTING SPDX example updated; `license_name: blessing` frontmatter in all 16 carrying .md files (.plans excluded). dgrep LMDB/heed tests deferred to author (sandbox EPERM) (.plans/license-header-blessing.md)~~
- ~~duplicate model loading: `fila search --update` built two ONNX sessions (`fila-cli/src/dgrep.rs` embedded the query, `dgrep::sync::sync` built its own service). `EmbeddingService` is now the single construction seam (`embed/service.rs`) and `sync`/`daemon::watch_loop` borrow it; the load banner is one-shot per process (`embed/announce.rs`); `BatchEmbedder` takes the resolved plan size instead of a hard-coded 32, so ORT sees the configured batch. Regression tests in `dgrep/tests/model_load_once.rs` (.plans/duplicate-model-load.md)~~
- ~~trace display refactor: flat uniform-column table in `write_trace_section` (fila-cli/src/render.rs) — `kind depth name [path]` header row, blank kind/depth for depth-0 nodes, no box drawing, no `depth:` word, section headers `Required by (N nodes) :`; contract tests updated (.plans/trace-display-refactor.md)~~
- ~~calls edge heuristic: substring matching (`source.contains("name(")`) produced hub nodes; replaced with token scan in `grahm/src/graph/calls.rs` resolving `Receiver::name(` against `Symbol.qualified_name` (qualified + receiver-suffix keys) and unambiguous bare names only; definition sites skipped, self/duplicate edges suppressed. Rust extractor now qualifies top-level symbols by file module (`processor.rs` -> `processor::*`); `required_by` keeps direct dependents and node `via` uses outgoing (dependency-evidence) kinds; trace text always prints the active `Via:` line and inline `depth:`/`via:` per entry (.plans/calls-edge-qualified.md)~~
- ~~trace `--via` filter: `--via imports,calls` allowlist restricts which edge kinds the traversal follows (traversal filter, not output filter); `EdgeKind::from_str` + `blast_radius_with_kinds` in grahm, `TraceQuery` builder in fila-cli, `Via:` header in text output, docs + tests (.plans/trace-via-filter.md)~~
- ~~trace edge-kind tagging: `ImpactedNode.via` labels each `required_by`/`depends_on` entry with the reaching edge kind(s); `blast_radius` no longer traverses `Contains` edges; `InheritsFrom` edges now emitted (child -> base) from `Symbol.bases` (python/java/js extractors) (.plans/trace-edge-kinds.md)~~
- ~~caution docs header being injected N times after N regenerations — `insert_blurb` only stripped an exact-match leading copy; whitespace-drifted copies accumulated. Now strips every leading copy whitespace-tolerantly (`docs-gen/src/compose.rs`), regression tests in `docs-gen/tests/blurb.rs`, docs regenerated with one header each (.plans/caution-header.md)~~
- ~~Fix batch sizing — outer batch 32 (embed/batch.rs:97) < inner ORT batch 256 (embedder.rs:341), so ONNX Runtime never sees more than 32 texts. Raise or remove the outer cap. — outer cap removed; `FastEmbedder` owns ORT batch size via `embed/batching.rs`: `DGREP_BATCH_SIZE` env > `fila.toml [index] batching_size` > RAM-adaptive equation (dims-aware, `adaptive_batch_min=64`, `adaptive_batch_factor=2`); CONFIG.md/FILA-TOML.md updated~~
- ~~Progress bar issues : ░ never goes away in the first bar, and never shows for the second bar. note the batch HH:MM:SS - this time ealpses with no bar changes.~~
- ~~adjust generated docs headers and markers: `fragment` to `snippet`, > CAUTION header replacement for hand-written and gen comment warnings~~
- ~~deduplicate documentation: machine-derived facts (clap flags, env vars, schema versions) generated from source via `gen-docs --facts`; prose fragments in `docs-gen/ref/*.md` composed into README/SKILL/PIPES/USAGE/CONFIG/SCHEMA/FILA-TOML via `just docs`; `verify-docs` (in `ci`) fails on drift. SETUP.md absorbed into `ref:install`; SKILL.md `model_cache` advice removed~~
- ~~add EmbeddingGemma300M via fastembed support /// Quantized (4-bit) onnx-community/embeddinggemma-300m-ONNX~~
- ~~surface schema versions in relevant locations, then consolidate schemas/contract to config.rs module(s), special document file(s)~~
- ~~fila CLI: restructure `fila index`(and`fila model`) into subcommand groups mirroring `fila config`—`init --force`(confirm wipe+reindex),`show` (stats); bare command shows -help. Explicitly notate the CLI schema~~
- ~~align dgrep println to info_print and --quiet: `dgrep::index::index` (~120) and `daemon/mod.rs` (~12) println! output is ungated by the quiet contract; gate before any fila-cli wiring of those entry points~~
- ~~do not silently erase databases~~
- ~~dgrep embedding: Local ONNX has no retry in either; B .unwrap()s mutex poison~~
- ~~dgrep embedding: Local models have no truncation in either codebase. max_input_bytes (default 24000) applies to the remote path only~~
- ~~`sync` never writes `db_metadata` (`dgrep/src/sync/mod.rs`), so sync-built stores carry no model record and `sync`'s "model changed → wipe and re-index" check silently no-ops on them; switching models would reuse incompatible embeddings~~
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

- ~~: integrate library crate readmes (dgrep, grahm, fila-cli, fila-hash, fila-syntax) and filament/SKILL.md into the fragment pipeline: crate READMEs carry stale upstream clone URLs and a self-contradictory dgrep description; decide per crate whether prose belongs in `docs-gen/ref/` fragments or stays hand-written, and compose via `docs-gen/index.toml` markers~~ the crate readmes are empty, non starter
- ~~+: integrate 'calling' feature into library~~ already exist
- ~~wire the dgrep `watch` daemon (`daemon::`, `watch::`) into `fila` subcommands; decide feature pass-through vs default~~piping and lazy index++
- ~~an idle-shutdown policy (e.g. auto shutdown after 15 min?) ~~ server removed
- ~~collapse the `watch` feature (daemon) and scan options into a command?~~ lazy index++
- ~~collapse --expand into fila search, use --narrow to reduce hit count for lateral step after semantic search~~ solved by piping commands

## Open Questions

??

- watch client separate process ?
- explore parallelize/concurrency/async embedding for `dgrep` and `grahm`, `rayon`, thread pool, batching `DGREP_BATCH_SIZE,
- search default lazy update, -u suppresses rather than triggers
- modularize out provider architecture? (drop model integration, outsource to llama or uni-xervo)? include model with package?
- is there ever a circumstance where we -dont- want the db update to run?
- outputs 0-based start / exclusive end, the old 0-based leak made find_impact queries unresolvable. Subtle but correct: in the fallback and gap paths A does start + 1 but leaves end unshifted, since a 0-based exclusive bound equals a 1-based inclusive line number. Consumers were updated in lockstep (A mcp/get_chunk.rs:362 subtracts 1 before slicing).
  • GapTracker::mark_covered is off-by-one in both. B semantic.rs:334 / A semantic.rs:677 are identical:
  for i in start_line..=end_line.min(self.covered.len().saturating_sub(1)) {
  The ..= marks the line at end_position().row as covered, but tree-sitter's end_position().row is exclusive — for a definition ending
  exactly at EOF that row equals lines.len(), so it marks one line past the definition. In A the covered bitmap is 0-based while chunk
  lines are 1-based; the bitmap is only ever indexed by tree-sitter rows (A semantic.rs:358, :692) so this stays internally coherent,
  but the last line of a file-ending definition is spuriously suppressed from gap output. For an empty file, covered.len() == 0,
  saturating_sub yields 0, start_line..=0 iterates row 0, the if i < self.covered.len() guard rejects it — safe.
  • split_if_needed / split_oversized line attribution drifts. A semantic.rs:592-594:

  chunk.start_line + i,
  chunk.start_line + end,
  With a 1-based start and i a 0-based offset within chunk.content, the first split part is reported at start_line + 0 — correct — but
  each subsequent part advances by stride, not by the number of lines actually consumed, and end is an exclusive bound added to an
  inclusive-based start. Identical code in B (B semantic.rs:251-252), so this is a shared latent bug, not a regression. It only fires
  when split_if_needed actually splits (chunk > 100 lines or > 2000 chars), and test_chunk_splitting (A semantic.rs:1123) never asserts
  on the line numbers.

- +: granular model refusal embedding? vs prefix version efuses an index whose provider/model/fingerprint/dimensions disagree with the active config.
- fragment sub-slicing: `ref:install` carry `<!-- ref:install:prereq -->` section markers compose subsets (install:prereq + install:model) vs separate summaries? may be over-engineering until the crate-README integration proves 2+ outputs need different subsets
- grahm reports are repo-level (summary), dgrep results are chunk-level, artifact must not blur which layer each
  field came from. `fila report` keeps the layers separate within one document. mind the drift

```

```

```

```

```
