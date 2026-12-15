# Plan: Replace LLM-based rerankers with TriPrism-Lite-V4 + BM25/heuristic combo

**Package:** `packages/semantic-core` (repo root: `filament`)
**Target file:** `semantic-core/src/reranker.ts`
**Goal:** Rerank without an LLM, minimal dependencies, local compute only.

## Context

`retriever.ts` already implements a 4-phase pipeline where Phase 4 is cross-encoder reranking over the top-15 fused + AST-expanded chunks. The retriever degrades gracefully when `reranker` is `null` (falls back to RRF order), so the change is isolated to `reranker.ts`.

Current `reranker.ts` provides:
- `OllamaReranker` — local LLM (qwen3:0.6b), sequential per-doc, slow, requires Ollama server.
- `CohereReranker` — remote LLM API, requires key.
- `NvidiaReranker` — remote LLM API, requires key.
- `VoyageReranker` — remote LLM API, requires key.
- `OpenAICompatibleReranker` — remote/local LLM chat API.

`createReranker()` defaults to `OllamaReranker` when nothing is configured.

## Decision

- **Model:** `https://huggingface.co/TriPrism/TriPrism-Lite-V4` — BERT-based, ~22M parameters, runs on local compute.
- **Runtime:** `@xenova/transformers` (Transformers.js) — runs the BERT cross-encoder in Node locally, no Python, no LLM server, no ONNX. ONNX was considered but will not run TriPrism Lite V4; Transformers.js is the correct fit.
- **Remove:** `OllamaReranker`, `CohereReranker`, `NvidiaReranker`, `VoyageReranker`, and `OpenAICompatibleReranker` from `reranker.ts`. All LLM-based providers are gone.
- **Add:** a `TriPrismReranker` (BERT cross-encoder via Transformers.js) and a `HybridReranker` that blends cross-encoder score with BM25 + heuristic signals.
- **Default:** `createReranker()` returns the `HybridReranker` (no external server, no API key, works out of the box).
- **Dependencies:** one new dependency — `@xenova/transformers`. No other ML/framework deps.

## Design

### 1. Model loading (Transformers.js)

- `@xenova/transformers` downloads `TriPrism-Lite-V4` from Hugging Face on first use and caches it locally.
- Model is a BERT cross-encoder: input is `[query, document]` pairs, output is a single relevance score per pair.
- Env overrides:
  - `TRIPRISM_MODEL_ID` — default `TriPrism/TriPrism-Lite-V4`.
  - `TRIPRISM_MODEL_PATH` — local override for offline/air-gapped.
- If the model fails to download or load, `HybridReranker` degrades to BM25+heuristic only (no throw).

### 2. TriPrismReranker

Implements the existing `Reranker` interface:

```ts
rerank(query, documents, topN?) => Promise<{ index, score }[]>
```

- Lazy-loads the model via `pipeline('text-classification', modelId)` or `AutoModelForSequenceClassification` + tokenizer from Transformers.js.
- Tokenizes `[query, document]` pairs as a BERT cross-encoder does (single sequence with separator).
- Runs inference, maps the relevance logit to a 0–1 score (sigmoid or min-max calibration).
- Batch-infers all documents where Transformers.js supports it; otherwise loops with concurrency control.
- Returns sorted results, sliced to `topN`.

### 3. HybridReranker (default)

Blends three signals into a single rerank score:

```
final = w_cross * crossEncoderScore + w_bm25 * bm25Score + w_heuristic * heuristicScore
```

Weights configurable via env, defaults favor the cross-encoder.

Signals:
- **Cross-encoder:** score from `TriPrismReranker` (0–1).
- **BM25:** reuse the lexical score already computed by the retriever (`ScoredChunk.lexicalScore`), normalized 0–1.
- **Heuristic:** cheap, zero-model features computed from `CodeChunk`/`ScoredChunk` metadata:
  - exact entity-name token overlap with the query,
  - entity-type boost (function/class/method > block/import),
  - freshness penalty for `dirty: true` chunks,
  - repo-filter match.

The `HybridReranker` receives the candidate pool (already scored by vector/BM25/graph) and enriches it, so it does not re-derive BM25 from scratch — it reads `lexicalScore` from the `ScoredChunk` entries. If a caller passes raw strings (no metadata), it degrades to cross-encoder-only.

### 4. Factory changes

`createReranker(provider)`:

- `'triprism'` → `new TriPrismReranker()`
- `'hybrid'` → `new HybridReranker()` (cross-encoder + BM25 + heuristic)
- `'none'` → `null`
- **default (no provider / unset)** → `new HybridReranker()` — replaces the old Ollama default.
- `'ollama'` / `'cohere'` / `'nvidia'` / `'voyage'` / `'openai-compatible'` / `'custom'` → throw a clear error: provider removed, use `'hybrid'` or `'triprism'`. (Callers must update config.)

Env vars removed / no longer used for the default path: `OLLAMA_HOST`, `RERANKER_MODEL` (Ollama), `COHERE_API_KEY` / `CO_API_KEY`, `NVIDIA_API_KEY`, `VOYAGE_API_KEY`, `CODE_SEARCH_RERANKER_BASE_URL`, `CODE_SEARCH_RERANKER_API_KEY`, `CODE_SEARCH_RERANKER_MODEL`.

New env vars: `TRIPRISM_MODEL_ID`, `TRIPRISM_MODEL_PATH`, `RERANKER_WEIGHT_CROSS`, `RERANKER_WEIGHT_BM25`, `RERANKER_WEIGHT_HEURISTIC`.

### 5. Retriever integration

No changes required to `retriever.ts` — it already accepts `Reranker | null` and falls back gracefully. The `HybridReranker` implements the same `Reranker` interface, so it plugs in directly. The candidate pool (top-15 fused + AST chunks) is passed as documents; `ScoredChunk` metadata (lexicalScore, dirty, entityName, etc.) is available for the heuristic/BM25 blend.

### 6. Tests

Add `__tests__/reranker-hybrid.test.ts` covering:
- `TriPrismReranker` returns scores in [0,1], sorted desc, correct `topN` slice.
- `HybridReranker` blends signals and reorders when weights change.
- `createReranker()` default returns a `HybridReranker`.
- `createReranker('ollama')` / `'cohere'` / `'nvidia'` / `'voyage'` / `'openai-compatible'` / `'custom'` all throw (removed providers).
- Graceful handling when model download/inference fails (fallback to BM25+heuristic only).

Mock the model inference (do not hit HF in unit tests); optionally an integration test that downloads the model once.

### 7. Deliverables

1. `semantic-core/src/reranker.ts` — remove all five LLM provider classes; add `TriPrismReranker`, `HybridReranker`; update `createReranker`; update env-var handling; add `@xenova/transformers` dependency.
2. `semantic-core/src/__tests__/reranker-hybrid.test.ts` — unit tests for the above.
3. `PLAN.md` — this file.
4. `package.json` — add `@xenova/transformers`.

### 8. Out of scope

- Changing `retriever.ts` logic.
- Changing `probe-rerankers.mjs` (references Cohere/NVIDIA; leave as-is or update separately).
- LLM-based reranking of any kind.

### 9. Risks / open questions

- **Transformers.js compatibility:** confirm `TriPrism-Lite-V4` loads via `AutoModelForSequenceClassification` / `text-classification` pipeline in Transformers.js. If the architecture is unsupported, fall back to a pure-TS heuristic reranker and ship model loading as a follow-up.
- **Cold start:** first run downloads the model (~tens of MB). Cache to disk; provide `TRIPRISM_MODEL_PATH` for offline.
- **Fallback quality:** if the model fails to load, `HybridReranker` must degrade to BM25+heuristic without throwing, matching the retriever's existing graceful-degradation contract.
