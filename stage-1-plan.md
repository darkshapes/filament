# Stage 1 Plan: semantic-core Pruning

**Source:** `stages.md` — "stage 1 semantic-core pruning"

**Goal:** Decouple `semantic-core` from LLM reliance. Remove `runLLM` / `claude-runner.ts`. Make `expertJudge` and `detectSemanticEdges` LLM-free by accepting preformatted input per their respective skill files. Breaking change — no backwards compatibility.

---

## Files affected

| File | Role in stage 1 |
|------|----------------|
| `semantic-core/src/claude-runner.ts` | Delete (does not exist on disk yet; remove all references) |
| `semantic-core/src/rag-evaluator.ts` | Remove `runLLM` import; refactor `expertJudge` to accept preformatted judge input (judge skill); `generateAnswer` / `judgeAnswers` also use `runLLM` — must be addressed |
| `semantic-core/src/semantic-edge-detector.ts` | Remove `callLLM` parameter from `detectSemanticEdges`; accept preformatted edge input (semantic edge skill) |
| `semantic-core/src/repo-profiler.ts` | Remove `runLLM` import and usage in `profileRepo` |
| `semantic-core/src/service-mesh-inferrer.ts` | Remove/commented-out `runLLM` usage in `inferOrphanConnections` |
| `semantic-core/src/indexer.ts` | Remove import from `./claude-runner.ts` (line 575) |
| `semantic-core/src/index.ts` | Verify barrel exports remain valid after edits |

---

## Phases

### Phase 1 — Audit and lock the scope

1. Confirm every file that imports `./claude-runner.ts` or references `runLLM`:
   - `rag-evaluator.ts` (generateAnswer, judgeAnswers, expertJudge)
   - `repo-profiler.ts` (profileRepo)
   - `service-mesh-inferrer.ts` (inferOrphanConnections — commented out)
   - `indexer.ts` (line 575, `await import("./claude-runner.js")`)
2. Read the two skill files for the target preformatted contracts:
   - `agents/expert-judge.skill.md` — `expertJudge` receives `{expert_answer, <mode>: {correctness, completeness, groundedness, hallucination_count, reasoning}}`
   - `agents/semantic-edge-detector.skill.md` — `detectSemanticEdges` receives `{ENTITY_LIST}` and `{FILE_CONTENTS}` preformatted
3. Record current function signatures and callers so nothing is silently broken.

**Exit criteria:** Complete inventory of all `runLLM`/`claude-runner` references; skill contracts understood.

---

### Phase 2 — Remove `claude-runner.ts` and `runLLM`

1. Delete `semantic-core/src/claude-runner.ts` if present (it is not on disk, but remove the import paths regardless).
2. Remove every `import { runLLM } from "./claude-runner.ts"` statement.
3. Remove the dynamic `await import("./claude-runner.js")` in `indexer.ts` (line 575) and the `isLlmAvailable()` guard that depends on it.
4. Remove the commented-out `runLLM` block in `service-mesh-inferrer.ts` (`inferOrphanConnections`, lines ~351-382).
5. Address `runLLM` usage in `generateAnswer` and `judgeAnswers` (`rag-evaluator.ts`) — either remove those functions, stub them, or replace the LLM call with a no-op/error, since stage 1 removes `runLLM` entirely.

**Exit criteria:** No file references `claude-runner.ts` or `runLLM`; `grep runLLM` returns zero hits.

---

### Phase 3 — Refactor `expertJudge` (rag-evaluator.ts)

Per `agents/expert-judge.skill.md`:

1. Change `expertJudge(query, answers, expertChunks, opts?)` so it no longer builds an LLM prompt or calls `runLLM`.
2. New signature: `expertJudge(query, answers, expertChunks, judgeOutput, opts?)` where `judgeOutput` is the preformatted JSON matching the skill contract:
   ```ts
   interface JudgeOutput {
     expert_answer: string;
     [mode: string]: {
       correctness: number;
       completeness: number;
       groundedness: number;
       hallucination_count: number;
       reasoning: string;
     };
   }
   ```
3. Keep the JSON parsing, scoring aggregation, and `JudgeResult` return shape intact.
4. Remove `EXPERT_JUDGE_SYSTEM` constant and the prompt-building logic.
5. Remove `generateAnswer` and `judgeAnswers` (or mark them as removed/deprecated) since they depend on `runLLM`.

**Exit criteria:** `expertJudge` compiles without `runLLM`; accepts preformatted judge output; returns `JudgeResult`.

---

### Phase 4 — Refactor `detectSemanticEdges` (semantic-edge-detector.ts)

Per `agents/semantic-edge-detector.skill.md`:

1. Remove the `callLLM: LLMCallFn` parameter from `detectSemanticEdges(repoPath, graph, callLLM, opts?)`.
2. New signature: `detectSemanticEdges(repoPath, graph, edgeInput, opts?)` where `edgeInput` is preformatted per the skill — the `{ENTITY_LIST}` and `{FILE_CONTENTS}` template variables are already filled by the caller (the future CLI package).
3. Remove `SEMANTIC_EDGE_PROMPT` template constant and prompt variable substitution logic.
4. Remove `LLMCallFn` type.
5. Keep candidate-file detection (orphan files, DI/event patterns), batching, edge validation (confidence >= 0.7, node existence), and `SemanticEdgeResult` return shape.

**Exit criteria:** `detectSemanticEdges` compiles without `callLLM`; no LLM call logic remains; accepts preformatted edge input.

---

### Phase 5 — Update barrel exports (index.ts)

1. Verify `export * from "./rag-evaluator.ts"` still matches the refactored exports (remove `generateAnswer`, `judgeAnswers` if deleted).
2. Verify `export * from "./semantic-edge-detector.ts"` matches the new signature.
3. Confirm no broken re-exports remain.

**Exit criteria:** `tsc -b` passes with no export errors.

---

### Phase 6 — Type-check and test

1. Run `tsc -b` in `semantic-core/` to confirm clean compilation. (Not runnable in sandbox — no `tsc` binary and no network to install.)
2. Run existing tests: `npm test` (or `tsc -b && node --test dist/__tests__/*.test.js`). (Not runnable in sandbox.)
3. Confirm no test imports `runLLM`, `claude-runner`, or the old `expertJudge`/`detectSemanticEdges` signatures. (Verified — zero hits.)

**Exit criteria:** Zero TypeScript errors; all existing tests pass. (To be verified locally.)

---

## What stage 1 intentionally does NOT do

- Does **not** create the `fila-cli` package (stage 2).
- Does **not** create `semantic-model` or `TriPrismReranker` (stage 3).
- Does **not** remove the LLM-based rerankers in `reranker.ts` (Ollama, Cohere, NVIDIA, Voyage, OpenAICompatible) — those use direct `fetch`, not `runLLM`, and are not in scope for stage 1.
- Does **not** add new env vars (`TRIPRISM_MODEL_ID`, etc.) — those are stage 3.

---

## Definition of done

- `claude-runner.ts` is gone; `runLLM` is fully removed.
- `expertJudge` accepts preformatted judge output per the judge skill — zero LLM calls.
- `detectSemanticEdges` accepts preformatted edge input per the semantic edge skill — zero LLM calls, no `callLLM` parameter.
- `semantic-core` compiles cleanly and all existing tests pass.
- No backwards compatibility is preserved (breaking change, as specified).
