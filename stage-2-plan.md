# Stage 2 Plan — `fila-cli`

**Goal:** Ship a new `fila-cli` package with five commands that drive the LLM-free `semantic-core` indexing/retrieval/judging/edge-detection stack:

| Command | semantic-core entry point |
|---|---|
| `fila index` | `src/indexer.ts` → `KnowledgeIndexer.buildKB` |
| `fila embed` | `src/indexer.ts` → `KnowledgeIndexer.embedChunks` |
| `fila query` | `src/retriever.ts` → `HybridRetriever.retrieve` + `src/graph-query.ts` |
| `fila judge` | `src/rag-evaluator.ts` → `expertJudge` (preformatted judge input) |
| `fila edge-detect` | `src/semantic-edge-detector.ts` → `detectSemanticEdges` (preformatted edge input) |

**Precondition:** Stage 1 must be complete first — `expertJudge` and `detectSemanticEdges` must not call an LLM directly; both accept preformatted caller-supplied output. `semantic-edge-detector.ts` must not import `runLLM`/`claude-runner`.

---

## Phase 0 — Scaffolding & package foundation

**Objective:** Create the `fila-cli` package, wire it to `semantic-core`, and establish the CLI runtime and config-loading layer.

**Deliverables:**
1. New directory `fila-cli/` with `package.json` (`@darkshapes/fila-cli`, type `module`, bin entry `fila`).
2. `tsconfig.json` extending the repo root settings, targeting the same Node version as `semantic-core`.
3. Dependency on `semantic-core` (workspace `path:` or relative `../semantic-core`) plus a minimal CLI argument parser (e.g. `commander` or `yargs` — keep it to one dependency).
4. `src/index.ts` (the `fila` binary) with subcommand dispatch: `index`, `embed`, `query`, `judge`, `edge-detect`.
5. `src/config.ts` — thin wrapper around `loadKnowledgeConfig(project)` from `semantic-core`, resolving `FILAN_HOME`/`~/.fila` and project YAML.
6. `src/logger.ts` — structured console logger used by all commands (progress, errors, debug flag).
7. Build script: `tsc -b` and a `bin` entry pointing at the compiled JS.
8. `README.md` for `fila-cli` with install + per-command usage.

**Exit criteria:**
- `fila --help` prints all five subcommands.
- `fila index --help`, `fila embed --help`, etc. print per-command options.
- `pnpm install` / `npm install` at repo root resolves `fila-cli` → `semantic-core` without errors.

---

## Phase 1 — `fila index` (buildKB)

**Objective:** Index one or more repos into a project knowledge base (chunks + AST graphs + cross-repo edges + metadata), without embedding.

**Mapping:** `KnowledgeIndexer.buildKB(project, repos, config, opts)`.

**CLI options:**
- `--project <name>` (required)
- `--repos <path>[,<path>...]` (required, one or more repo paths)
- `--force` (full rebuild, ignore cache)
- `--progress` / `--quiet` (logging verbosity)

**Implementation steps:**
1. Parse repo paths into `IndexTarget[]` (detect language from manifest/extension; default `respectIgnore: true`).
2. Load `KnowledgeConfig` via `loadKnowledgeConfig(project)`.
3. Instantiate `KnowledgeIndexer`, call `buildKB` with detailed progress callbacks.
4. Print summary: repos skipped/built, chunk count, cross-repo edge count, duration, `chunks.json` path.
5. Exit non-zero on fatal error; log warnings for per-repo graph/build failures without aborting the whole run.

**Exit criteria:**
- `fila index --project demo --repos /path/to/repo1,/path/to/repo2` produces `~/.fila/knowledge-base/demo/chunks.json`, `system_graph_v2.json`, and per-repo `index_meta.json`.
- Unchanged repos are skipped (SHA/content-hash check works).
- Changed files only are re-chunked incrementally.

---

## Phase 2 — `fila embed` (embedChunks)

**Objective:** Embed new/changed chunks into LanceDB, reusing existing vectors where possible, and rebuild the FTS index.

**Mapping:** `KnowledgeIndexer.embedChunks(project, config, opts)`.

**CLI options:**
- `--project <name>` (required)
- `--provider <embedding-provider>` (override config; e.g. `ollama`, `openai-compatible`, `auto`)
- `--progress` / `--quiet`

**Implementation steps:**
1. Load config; resolve embedding provider (CLI flag overrides config/env).
2. Instantiate `KnowledgeIndexer`, call `embedChunks` with progress callbacks.
3. Print summary: new chunks embedded, chunks reused, stale rows removed, duration, provider/dimensions.
4. Surface adaptive-retry and batch-splitting events in debug log.

**Exit criteria:**
- `fila embed --project demo` populates `~/.fila/knowledge-base/demo/lancedb` with vectors and a working FTS index.
- Re-running with no changes reports "All chunks already embedded" and does no embedding.
- Changing one file re-embeds only that file's chunks.

---

## Phase 3 — `fila query` (HybridRetriever + graph-query)

**Objective:** Retrieve ranked, reranked chunks for a natural-language or identifier query, with optional graph expansion and repo filtering.

**Mapping:** `HybridRetriever.retrieve(query, opts)` + `graph-query.ts` helpers (`findRelatedNodes`, `getDependencyChain`, `findAffectedRepos`).

**CLI options:**
- `--project <name>` (required)
- `--query <text>` (required)
- `--repos <name>[,...]` (optional repo filter)
- `--mode <vector|bm25|vector+bm25|vector+graph|vector+bm25+graph|ast>` (default `vector+bm25+graph`)
- `--reranker <ollama|cohere|voyage|openai-compatible|none>` (default from config)
- `--max-chunks <n>` (default from config)
- `--max-tokens <n>` (default from config)
- `--graph-context` (include graph context in output)
- `--output <json|text>` (default `text`)

**Implementation steps:**
1. Load config; create embedding provider and (optionally) reranker via `createReranker`.
2. Open the LanceDB `VectorStore` at the project path.
3. Build `HybridRetriever` (with optional `QueryRouter` if repo profiles exist).
4. Call `retrieve`; optionally run `findRelatedNodes` / `getDependencyChain` for graph context.
5. Print results: ranked chunks with score, source, explanation, file:line, and content preview; plus `graphContext` and `totalTokens` when requested.
6. JSON mode emits the full `RetrievalResult` shape.

**Exit criteria:**
- `fila query --project demo --query "where do we validate booking seat tiers?"` returns ranked chunks with hybrid scores.
- `--mode ast` and `--mode bm25` work independently.
- `--reranker none` skips reranking and falls back to RRF order.
- Graph context is populated when the project graph exists.

---

## Phase 4 — `fila judge` (RAG expert judging)

**Objective:** Score candidate answers against preformatted judge output; no LLM call inside `fila-cli`.

**Mapping:** `expertJudge(query, answers, expertChunks, judgeOutput, opts)` from `src/rag-evaluator.ts`.

**CLI options:**
- `--project <name>` (required)
- `--query <text>` (required)
- `--answers <json-file>` (required: `{"mode-a": "answer text", ...}`)
- --judge-output <json-file> (required: preformatted `JudgeOutput` per the judge skill contract)
- --expert-chunks <json-file> (optional: `ScoredChunk[]` used for grounding context)
- --output <json|text> (default `text`)

**Implementation notes:**
- `fila-cli` does **not** call an LLM. The caller is responsible for producing the judge output (e.g. via an external judge step) and passing it in.
- Validate the judge-output JSON shape against `JudgeOutput` before calling `expertJudge`.
- Print per-mode scores (`correctness`, `completeness`, `groundedness`, `overall`, `reasoning`) plus the expert answer if present.

**Exit criteria:**
- `fila judge` parses preformatted judge input and emits aggregated `JudgeResult` scores.
- Missing or malformed judge output produces a clear error (no silent fallback to hallucinated scores).

---

## Phase 5 — `fila edge-detect` (semantic edge detection)

**Objective:** Detect semantic edges between repos from preformatted graph/entity input; no LLM call inside `fila-cli`.

**Mapping:** `detectSemanticEdges(repoPath, graph, preformattedOutput, opts)` from `src/semantic-edge-detector.ts`.

**CLI options:**
- `--project <name>` (required)
- --repo-path <path> (required)
- --graph <json-file> (required: existing `GraphifyOutput`/project graph JSON)
- --preformatted <json-file> (required: preformatted semantic-edge input per the semantic-edge skill)
- --output <json|text> (default `text`)

**Implementation notes:**
- `fila-cli` does **not** call an LLM. Preformatted output is produced externally and passed in.
- Load the graph JSON, pass it plus the preformatted input to `detectSemanticEdges`.
- Print detected edges (source, target, type, confidence, evidence).

**Exit criteria:**
- `fila edge-detect` returns edges from preformatted input without invoking any model.
- Invalid graph or missing preformatted input produces a clear error.

---

## Phase 6 — Integration, testing & polish

**Objective:** Harden the CLI, add tests, and verify end-to-end stage 2 flows.

**Deliverables:**
1. Unit tests for CLI argument parsing and config loading (`src/__tests__/`).
2. Integration test script exercising the full pipeline: `index` → `embed` → `query` on a small fixture repo.
3. Verify stage 1 precondition: grep confirms no `runLLM`/`claude-runner`/`callLLM` imports in `expertJudge` or `detectSemanticEdges`.
4. Add `fila-cli` to the repo root workspace/test scripts if a monorepo tool is used.
5. Final `README.md` with worked example covering all five commands.

**Exit criteria:**
- `fila index` + `fila embed` + `fila query` run end-to-end on a fixture repo without manual intervention.
- All CLI commands exit non-zero on invalid input and zero on success.
- Lint/type-check passes for `fila-cli`.

---

## Ordering notes

- Phases 0–3 are the core indexing/retrieval spine and should be done in order.
- Phases 4–5 (judge, edge-detect) are independent of each other and of the query path; they can be built in parallel once Phase 0 is done.
- Phase 6 runs last and validates the whole stage.
