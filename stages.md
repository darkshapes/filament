stage 1 semantic-core pruning
decouple llm reliance
remove `runLLM`
remove `claude-runner.ts`
import must be removed from `rag-evaluator.ts` `expertJudge`
import must be removed from `semantic-edge-detector.ts` `detectSemanticEdges`

- `OllamaReranker` — local LLM (qwen3:0.6b), sequential per-doc, slow, requires Ollama server.
- `CohereReranker` — remote LLM API, requires key.
- `NvidiaReranker` — remote LLM API, requires key.
- `VoyageReranker` — remote LLM API, requires key.
- `OpenAICompatibleReranker` — remote/local LLM chat API.
  `CO_API_KEY`, `NVIDIA_API_KEY`, `VOYAGE_API_KEY`, `CODE_SEARCH_RERANKER_BASE_URL`, `CODE_SEARCH_RERANKER_API_KEY`, `CODE_SEARCH_RERANKER_MODEL`.
- `callLLM` removed, expertJudge and detectSemanticEdges must not make any calls to llm.
- `expertJudge(query, answers, expertChunks, opts)` should receive preformatted output specified in 'judge' skill file
- detectSemanticEdges(repoPath, graph, callLLM, opts)` and {ENTITY_LIST}` `{FILE_CONTENTS}`should receive preformatted output specified in ' semantic edge' skill file
  breaking change, no backwards compatibility. clean and independent code
  these functions will be called from a separate cli package built in the following stages

stage 2
new package, fila-cli
`fila index` src/indexer.ts buildKB
`fila embed` src/indexer.ts embedChunks(project, config, opts?)
`fila query` src/retriever.ts HybridRetriever retrieve(query) src/graph-query.ts —
`fila judge` — RAG expert judging. uses judge skill, then pass to `expertJudge(query, answers, expertChunks, opts)`.
`fila edge-detect` — semantic edge detection. use semantic skill, then pass to `detectSemanticEdges(repoPath, graph, callLLM, opts)`.

stage 3
new package, semantic-model
https://huggingface.co/TriPrism/TriPrism-Lite-V4 — BERT-based, ~22M parameters, runs on local compute.
`@huggingface/transformers`
`TriPrismReranker` (BERT cross-encoder via Transformers.js) rerank(query, documents, topN?) => Promise<{ index, score }[]>
`HybridReranker`(blends cross-encoder score with BM25 + heuristic signals) final = w*cross * crossEncoderScore + w*bm25 * bm25Score + w_heuristic \* heuristicScore
createReranker()`returns the`HybridReranker`New env vars:`TRIPRISM_MODEL_ID`, `TRIPRISM_MODEL_PATH`, `RERANKER_WEIGHT_CROSS`, `RERANKER_WEIGHT_BM25`, `RERANKER_WEIGHT_HEURISTIC`.

Proceed with phase 1 of stage-1-plan.md
