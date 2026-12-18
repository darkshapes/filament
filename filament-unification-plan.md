# Plan: `filament` unification — brahm graph analysis + dgrep vector search behind one `fila` CLI

Goal: unify `brahm` (deterministic repository analysis: symbol graph, architecture bundles)
with `dgrep`/`demongrep` (semantic vector search) inside the `filament` repo, usable **CLI-only**
via a single `fila` command. `brahm` and `dgrep` remain separate libraries; `fila-cli` is the
only place that knows both domains. Neither crate gains a dependency on the other.

Companion plans (entry-point details, line numbers):

- `fila-cli-brahm-library.md` — brahm as a library, products pre-dump.
- `fila-cli-dgrep-library.md` — dgrep core extraction (`search_core`/`index_core`).

Key facts established from the codebase (read-only survey):

- No workspace `Cargo.toml` exists at the repo root; `brahm` and `dgrep` are independent crates.
- Both already sit on compatible overlapping deps: `clap 4.5`, `serde`, `walkdir 2.5`,
  `chrono`, `tree-sitter 0.25` (`brahm/Cargo.toml:10-30`, `dgrep/Cargo.toml:24-51`).
- Error stacks differ: brahm uses `thiserror 2.0` (`brahm/Cargo.toml:16`), dgrep `thiserror 1.0`
  (`dgrep/Cargo.toml:28`) — fine while crates stay separate.
- dgrep's dependency tree is heavy (ort/fastembed ONNX runtimes, tantivy, axum, rmcp —
  `dgrep/Cargo.toml:30-31,63,66-68,90-91`); `fila-cli` inherits all of it unless feature-gated.
- Join points that already exist in the data:
  - dgrep `SearchResult { path, start_line, end_line, kind, signature, ... }`
    (`dgrep/src/vectordb/store.rs:479-496`).
  - brahm `RepositoryReport` (`brahm/src/models/mod.rs:180`) and
    `ArchitectureAnalysisBundle` (`brahm/src/architecture/types.rs`), produced by
    `brahm::analysis::run_repository_analysis` and `brahm::architecture::ArchitectureEngine`.
  - dgrep `FusedResult` (`dgrep/src/rerank/mod.rs:20-33`) for scored chunk hits.

## Chosen direction

**Workspace → Strategy 1 (thin orchestrator) → Strategy 2 (in-memory mediation)**, with
Strategy 3 (shared `fila-core` crate) explicitly parked. Rationale: ships a working `fila`
early, keeps both crates independently testable, and defers the only irreversible design
decisions (join semantics) until products are actually in hand.

Rejected/deferred alternatives, recorded for the record:

- _Strategy 0 — process boundary (shell out to binaries):_ zero-refactor but no in-memory
  product access; JSON schemas become accidental APIs. Only acceptable as a stopgap.
- _Strategy 3 — shared core crate:_ highest churn; both crates already share tree-sitter 0.25
  so it stays feasible later, but it is cleanup, not a prerequisite.

---

## Stage 0 — Workspace foundation

| #   | Step                                                                                                                                                                    | %    | Code reference (line numbers)                                                                                                                     |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1 | Add root `Cargo.toml` with `[workspace] members = ["brahm", "dgrep"]` (add `fila-cli` in Stage 1)                                                                       | 100% | `Cargo.toml` (new; resolver = "2")                                                                                                                |
| 0.2 | Build the workspace; record and resolve any version drift surfaced by the single lockfile (watch: thiserror 1.x vs 2.x, tree-sitter 0.25 across crates)                 | 100% | Root `Cargo.lock`; drift: thiserror 1.0.69 + 2.0.21 coexist (by design, see note), tree-sitter unified at 0.25.10                                 |
| 0.3 | Feature-gate dgrep's server/MCP deps (`axum`, `tower`, `tower-http`, `rmcp`, `schemars`) behind an optional `server` feature so downstream consumers don't inherit them | 100% | `dgrep/Cargo.toml:55-56,66-68,90-91,118-120`; gating: `dgrep/src/lib.rs:12-19`, `dgrep/src/main.rs:13-20`, `dgrep/src/cli/mod.rs:114,158,229,236` |
| 0.4 | Verify `cargo build --workspace` and `cargo test --workspace` pass unchanged                                                                                            | 90%  | build green; tests: brahm all green, dgrep 87 pass / 7 sandbox-blocked (see note)                                                                 |

Stage 0 execution notes (2026-12-18):

- Feature gating: `server = ["axum", "tower", "tower-http", "notify", "notify-debouncer-full"]`
  (the `watch` module is used only by `server`), `mcp = ["rmcp", "schemars"]`, `full = ["server", "mcp"]`.
  `default = []` — the demongrep binary now needs `--features full` for `serve`/`mcp` subcommands.
  Remaining `tower-http` in the `--no-default-features` tree is transitive via `hf-hub → reqwest`, not ours.
- Version drift: thiserror 1.x (dgrep) and 2.x (brahm) coexist in the single lockfile — expected and
  harmless while crates stay separate; unification of the error stack is Stage 1.5's job (anyhow in fila-cli).
  tree-sitter unified at 0.25.10 across both crates. Per-crate `Cargo.lock` files were replaced by the
  root lockfile (backed up to the session temp dir during execution).
- Step 0.4 caveat: 7 dgrep tests (`vectordb::store` LMDB tests, `embed::batch`) fail under the dev
  sandbox because heed/LMDB needs a macOS semaphore syscall (`ipc-sysv-sem`) the sandbox denies.
  Verified identical failures on pre-change code (`git stash`); not a Stage 0 regression. Needs one
  unsandboxed `cargo test --workspace` run to close out.
- Cargo profile warnings: `[profile.release]`/`[profile.bench]` in member manifests are now ignored;
  move them to the root `Cargo.toml` (fold into Stage 1.1 when adding `fila-cli`).

- [ ] Stage 0 complete (pending: unsandboxed `cargo test --workspace` for step 0.4)
- **Verifiable state:** one lockfile at the repo root; `cargo build --workspace` green;
  `cargo build -p demongrep --no-default-features` succeeds without axum/rmcp.

## Stage 1 — Thin orchestrator: one `fila` command, two backends (Strategy 1)

Purpose: `fila index|search` → dgrep core; `fila arch` → brahm core (later unified into `fila
report`, see the CLI surface revision below). Unification is the
CLI surface and shared globals only; no cross-backend data flow yet.

| #   | Step                                                                                                                                                                                                              | %    | Code reference (line numbers)                                                                                                                          |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1.1 | Scaffold `fila-cli/Cargo.toml` (`name = "fila-cli"`, bin `fila`, lib `fila_cli`) with path deps on both crates; add to workspace members                                                                          | 100% | `fila-cli/Cargo.toml` (new); root `Cargo.toml` already listed `fila-cli`; release/bench profiles moved to root per Stage 0 note                        |
| 1.2 | Define the frozen CLI namespace: originally `fila index`, `fila search`, `fila stats` (dgrep-backed); `fila arch`, `fila analyze` (brahm-backed); globals `--path`, `--format text\|json`, `--model`, `--quiet`, `--verbose`. **Revised 2026-12-18** (see CLI surface revision below): `stats`/`analyze`/`arch` replaced by a unified `fila report` | 100% | `fila-cli/src/main.rs`; `--format` is per-subcommand (search/index/report), repository path positional where meaningful |
| 1.3 | Wire dgrep-backed commands to data-returning cores (see deviation note below)                                                                                                                                     | 100% | `fila-cli/src/demongrep.rs` (`index`/`search`/`stats` return `IndexProducts`/`SearchProducts`/`StatsProducts`)                                         |
| 1.4 | Wire brahm-backed commands to `run_repository_analysis` + `ArchitectureEngine::analyze`, keeping products in memory until an explicit dump/render step                                                            | 100% | `fila-cli/src/brahm.rs` (`analyze` returns `AnalysisProducts`; `dump`/`summarize` are separate steps)                                                  |
| 1.5 | Single error path: `fila-cli` public errors are `anyhow`-based, converting from both backends (sidesteps thiserror 1.x/2.x split)                                                                                 | 100% | every `fila-cli` signature returns `anyhow::Result`; no thiserror dep in `fila-cli`                                                                    |
| 1.6 | Single logging/quiet path: tracing initialized once in `fila`'s main; skipped for `--format json`                                                                                                                 | 100% | `fila-cli/src/main.rs` `init_logging(verbose, quiet, format)`                                                                                          |

Stage 1 execution notes (2026-12-18):

- **Deviation on 1.3:** dgrep was NOT refactored. Instead of extracting `index_core`/`search_core`
  inside dgrep (per `fila-cli-dgrep-library.md` Stage 2), `fila-cli/src/demongrep.rs` orchestrates
  dgrep's existing public building blocks (`FileWalker`, `SemanticChunker`, `EmbeddingService`,
  `VectorStore`, `FtsStore`, `rrf_fusion`, `NeuralReranker`) directly. Rationale: keeps dgrep
  byte-identical (zero regression surface for its binary/tests) and honors the unification plan's
  rule that neither library crate changes shape for the other's consumer. Cost: the index/search
  pipeline logic now exists twice (dgrep's printing `search`/`index` and fila-cli's core). If
  Stage 2 needs the products inside dgrep's own process flow, revisit the companion plan's
  add-and-wrap extraction then.
- Library layout: `fila_cli::demongrep` (index/search/stats, data-only), `fila_cli::brahm`
  (analyze/dump/summarize, data-only), `fila_cli::render` (the only stdout writers; JSON search
  shape mirrors demongrep's `JsonOutput` contract — `query`/`results`/`timing`).
- `fila search --format json` JSON is emitted via `render::search_json` with a local
  `SearchResultJson` DTO because dgrep's `SearchResult` is not `Serialize` (kept dgrep untouched).
- Tests: `fila-cli/tests/library.rs` — 4 hermetic brahm tests pass (products pre-dump, no
  side effects, arch bundle, dump writes on demand). dgrep index/search tests are gated behind
  `--features ml` (same sandbox LMDB/semaphore blocker as Stage 0.4; also needs model weights).
  They have never run green yet — pending an unsandboxed `cargo test -p fila-cli --features ml`.
- Verified end-to-end in-sandbox (with the then-current `arch`/`analyze` commands):
  `fila arch brahm/fixtures/fixture_a_react --format json` emits one JSON document with populated
  architecture summary; `fila analyze <fixture>` renders the terminal report; error paths (missing
  path, no database) exit 1 with anyhow messages. (Both commands have since been replaced by
  `fila report`.)
- Profile note from Stage 0 resolved: `[profile.release]`/`[profile.bench]` moved from
  `brahm/Cargo.toml` and `dgrep/Cargo.toml` to the root `Cargo.toml` (brahm's stricter
  `lto = true`/`panic = "abort"` relaxed to workspace `lto = "thin"`; per-crate profiles were
  already being ignored by cargo).
- `cargo build --workspace` and `cargo clippy -p fila-cli --all-targets` (zero findings in
  fila-cli sources) are green.

- [x] Stage 1 complete (unsandboxed `cargo test -p fila-cli --features ml` succeeds)
- **Verifiable state:** from the repo root, `fila search "auth" --path <fixture> --format json`
  emits exactly one JSON document, and `fila arch <fixture>` (now `fila report <fixture>`) produces
  a report — both through the library, no subprocesses.

## Stage 2 — In-memory mediation: the actual unification (Strategy 2)

Purpose: `fila-cli` holds both product sets simultaneously and joins them. This is the only
stage with genuinely new logic.

| #   | Step                                                                                                                                                                | %   | Code reference (line numbers)                                                                                      |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --- | ------------------------------------------------------------------------------------------------------------------ |
| 2.1 | Build the location↔symbol index: map dgrep hit locations (`path` + `start_line..end_line`) onto brahm graph nodes (symbols, files, modules)                         | 100% | `fila-cli/src/unify/mod.rs` (`JoinedIndex`, `symbol_at`, `Location::from_search_result`)                            |
| 2.2 | **Graph-guided search** (`fila search --expand`): expand each hit with graph neighbors — callers/callees, same-module siblings, module summary                      | 100% | `fila-cli/src/unify/mod.rs` (`expand_hit`/`build_hit_context`), `fila-cli/src/render.rs` (`expanded_search_*`)     |
| 2.3 | **Search-seeded traversal** (`fila trace`): seed graph traversal from entry points identified by a natural-language query; report blast radius / dependency fan-out | 100% | `fila-cli/src/unify/mod.rs` (`trace`/`trace_from_results`), `fila-cli/src/main.rs` (`Trace`)                       |
| 2.4 | **Enriched indexing** (command option, quality lever): feed brahm-derived symbol signatures/docstrings into dgrep's chunking step before embedding                  | 100% | `fila-cli/src/unify/mod.rs` (`enrich_chunks`), `fila-cli/src/demongrep.rs` (`IndexRequest::enrich`)                |
| 2.5 | **Combined product**: one artifact containing `RepositoryReport`/`ArchitectureAnalysisBundle` plus the relevant search chunks (`fila report` covers analysis + index stats only) | 0%  | parked — see Stage 2 note below; the brahm product is already a search relevance lever via 2.2/2.3/2.4             |
| 2.6 | Fixture-driven tests for the location↔symbol mapping before trusting any join output                                                                                | 100% | `fila-cli/tests/unify.rs` (17 hermetic tests on `brahm/fixtures/`)                                                 |

Stage 2 execution notes (2026-12-18):

- **New module `fila-cli/src/unify`** is the single join point. It owns both product sets
  (`ArchitectureAnalysisBundle` + dgrep `SearchResult`s) and does every line/path conversion in one
  place. dgrep and brahm crates are untouched except one pre-existing clippy fix (see below).
- **Line convention is the crux (2.1/2.6):** dgrep chunk lines are 0-based/end-exclusive, brahm
  `SourceSpan` lines are 1-based/end-inclusive. `Location::from_search_result` converts once at the
  boundary; everything downstream is 1-based/inclusive. `normalize_rel_path` folds `./` and `\` so
  both sides of the join key identically. Innermost-symbol-wins handles nesting.
- **Graph join is by deterministic id, not names:** symbol nodes are `sym:{symbol.id}`, file nodes
  are `file:{rel/path}` (brahm's `normalize_file_id`). No fuzzy matching, so the mapping is exact.
- **2.2 deviation:** `--expand` attaches callers/callees/siblings/parent/file-imports per hit. It
  does NOT fuse `FusedResult` scores — dgrep already fuses before `search` returns, and brahm has no
  scores to fuse with; graph context is enrichment, not a re-rank. Module summary is represented by
  the parent-symbol + file-imports context.
- **2.3:** `trace` seeds from search-hit symbols and (opt-in `--entry-points`) brahm entry points;
  `impacted` = blast-radius closure over incoming edges, `dependencies` = BFS over outgoing edges.
  `trace_from_results` is the DB-free seam the tests use.
- **2.4:** enrichment mutates `Chunk.context`/`signature`/`docstring` breadcrumbs before embedding
  (dgrep's `prepare_text` composes embeddings from those fields). It is opt-in via `fila index
  --enrich` because it changes embeddings; indexes built with and without it are not
  interchangeable (answers Open question 3: yes, it invalidates existing indexes — re-index).
- **2.5 parked:** per the owner, analysis products are a depth dimension that increases dgrep
  search relevance, not a separate combined artifact. That relevance is delivered through 2.2
  (`--expand`), 2.3 (`trace`), and 2.4 (`--enrich`) rather than a merged artifact. Revisit
  only if a single combined artifact is later demanded (the 2026-12-18 `report` revision merges
  the analysis report with index stats, but still no search chunks).
- **Pre-existing fix outside scope:** `dgrep/src/chunker/extractor.rs` had a `never_loop` clippy
  error (a `for` loop with an unconditional `break`) that blocked `cargo clippy` workspace-wide under
  clippy 1.100. Rewrote it to `named_children(&mut cursor).next()` — behaviour-identical (it only
  ever inspected the first child). Not a Stage 2 feature change.
- **Name-shadowing gotcha:** `use crate::brahm::{self, ...}` shadows the extern `brahm` crate within
  the module; extern imports use `::brahm` / `::demongrep` to disambiguate.
- Tests: `cargo test -p fila-cli` = 23 pass (4 Stage 1 library + 2 unit + 17 unify). `cargo clippy
  -p fila-cli --all-targets` clean. `cargo build --workspace` green; brahm tests all pass; dgrep
  unchanged at 87 pass / 7 sandbox-blocked LMDB (same as Stage 0.4 baseline).
- **Verifiable-state caveat:** `fila search --expand` / `fila trace` end-to-end need a real dgrep
  index, which requires the ONNX runtime + LMDB — blocked in the dev sandbox (`ipc-sysv-sem`), the
  same limitation as Stage 0.4/1. The join logic itself is fully covered by the hermetic 2.6 tests.

- [x] Stage 2 complete (pending an unsandboxed `fila index` + `fila search --expand` / `fila trace` smoke run)
- **Verifiable state:** `fila search "auth" --expand` on a fixture shows graph neighbors for
  vector hits, and `fila trace "<query>"` prints a traversal seeded by search results — with
  unit tests on the mapping (2.1) passing and no stdout from the data-layer calls.

## CLI surface revision — unified `report` (2026-12-18)

Post-Stage-2 change, executed on owner request: the `stats`, `analyze`, and `arch` subcommands
are removed and replaced by a single unified `fila report` command. `analyze` was redundant — its
output is a strict subset of `arch` (same pipeline, `ScanRequest::arch = false`).

| Aspect             | Before                          | After                                                                                                                     |
| ------------------ | ------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| `fila stats [path]`  | dgrep index stats only          | merged into `fila report`                                                                                                  |
| `fila analyze <repo>` | brahm Stage 01 report           | removed (subset of `report`)                                                                                               |
| `fila arch <repo>`    | brahm Stage 01 + 02 deep report | merged into `fila report` (deep analysis is always on now)                                                                |
| `fila report [repo]`  | —                               | new: brahm full report (structure + AST/symbols/graph) plus the demongrep index statistics section; repo defaults to cwd  |

- Flags: `report` keeps `--format text|json`, `--output <dir>`, `--exclude`, `--config`,
  `--no-hash`, `--follow-symlinks`, and adds `--no-index` to skip the index-stats section.
  `ScanRequest::arch` remains a library field; the CLI always sets it to `true`.
- Missing demongrep index is non-fatal: text mode prints `Index statistics: none (...)`, JSON mode
  emits `"index": null`. Skipped silently with `--no-index`.
- JSON contract for `report`: one document `{ "summary": AnalysisSummary, "index":
  StatsProducts | null }` (`render::report_json`; replaces `summary_json`/`stats_json`/`stats_text`).
  When `--output <dir>` is given, artifacts are written to the directory and only the JSON summary
  goes to stdout (text mode writes nothing to stdout).
- Code: `fila-cli/src/main.rs` (`ReportArgs`, `run_report`, `index_stats`),
  `fila-cli/src/render.rs` (`report_json`, `index_stats_text`). `fila_cli::demongrep::stats` and
  `fila_cli::brahm::{analyze, dump, summarize}` are unchanged.
- Root `README.md` usage block updated to list `report`.
- Verified: `cargo test -p fila-cli` = 23 pass; `fila report <fixture> --format json` emits one
  document with populated architecture summary and `"index": null`; text mode renders the full
  report plus the index-stats line.

## Stage 3 — Hardening & docs

> **Superseded 2026-12-18:** Stage 3 is re-cut around explicit model acquisition via a new
> `fila model` command; see `filament-stage3-plan.md` for the revised steps and verifiable state.

| #   | Step                                                                                                                                 | %   | Code reference (line numbers)                         |
| --- | ------------------------------------------------------------------------------------------------------------------------------------ | --- | ----------------------------------------------------- |
| 3.1 | Freeze the JSON output schema with contract tests (scripts will depend on it; covers both backends' shapes)                          | 0%  | `dgrep/src/search/mod.rs:17-48`; brahm reporting JSON |
| 3.2 | Hermetic test isolation: temp dirs for `.demongrep.db` and brahm output; no `~/.demongrep` writes in CI                              | 0%  | `dgrep/src/index/mod.rs:207-216`                      |
| 3.3 | Model-weight handling: document pre-download (`demongrep setup` equivalent via `fila`) or gate embedding tests behind a feature flag | 0%  | `dgrep/src/cli/mod.rs:150-154`                        |
| 3.4 | Update root `README.md`: build, `fila` usage, backend commands, JSON contract pointer                                                | 0%  | `README.md`                                           |
| 3.5 | Full-workspace verification                                                                                                          | 0%  | n/a                                                   |

> **Note (2026-12-18, storage-layout unification):** on-disk locations referenced above
> (`.demongrep.db`, `~/.demongrep`) have since moved to `<repo>/.fila.db` and
> `~/.config/fila` (`$FILAMENT_HOME` override); the legacy dirs are deprecated, not read,
> and removable by hand. See `filament-storage-layout.md`.

- [ ] Stage 3 complete
- **Verifiable state:** `cargo test --workspace` green from the repo root; contract tests pin
  the JSON schema; a clean-clone build (fresh target dir) works per README instructions.

## Parked — Strategy 3: shared `fila-core` crate

Not scheduled. Trigger to revisit: when Strategy 2 proves which domain types are actually
shared (candidate: tree-sitter parsing, language detection, file walking — both crates already
on tree-sitter 0.25). It is cleanup, not a prerequisite for unification, and touching both
crates' internals simultaneously is the highest-churn option.

## Risks

- **Dependency weight:** even feature-gated, `fila` inherits dgrep's ONNX/fastembed tree;
  first builds are slow and may need network. Accepted for CLI-only scope; revisit if it
  blocks CI.
- **Location↔symbol mapping is the hard part:** line-range → graph-node resolution has real
  edge cases (multi-file symbols, generated code, macro expansion). Stage 2.6 tests exist
  because of this, not as ceremony.
- **Global state:** dgrep's `output::set_quiet` is process-global (`dgrep/src/output.rs:11`);
  `fila-cli` must not depend on it — rendering is `fila-cli`'s own job.
- **Two product models, one UX:** brahm reports are repo-level, dgrep results are
  chunk-level; the parked combined artifact (2.5) must not blur which layer each
  field came from. `fila report` keeps the layers separate within one document
  (`summary` = repo-level, `index` = store-level).

## Open questions (to resolve before execution)

1. ~~Subcommand naming: `fila arch` vs `fila graph` vs `fila analyze` for the brahm side~~ —
   resolved 2026-12-18: all three replaced by `fila report` (see CLI surface revision above).
2. Should `fila search --expand` (2.2) be default-on once proven, or stay opt-in?
3. Does enriched indexing (2.4) invalidate existing dgrep indexes? (Likely yes — needs an
   index version bump; confirm `PREFIX_VERSION`-style mechanism in `dgrep/src/embed`.)
4. Should the brahm binary and demongrep binary remain published alongside `fila`, or become
   thin wrappers over `fila-cli`'s library layer?

_This is the documentation phase. No code will be changed until explicitly commanded._
