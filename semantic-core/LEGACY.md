# `@anvil/knowledge-core` — Overview

**Your codebase, retrievable.**

`knowledge-core` is the knowledge stack behind the filament development. It turns one or more git repositories into a searchable, graph-aware knowledge base that agents can query with natural language, identifiers, or error codes — surfacing the _whole_ codebase, not just the file you happened to open.

## What it does

- **AST-aware chunking** — `tree-sitter` WASM parses TS/JS/TSX/Go/Python/Rust/Java/PHP into function/class/method boundaries (regex fallback for other languages), so chunks never cut a function in half.
- **Hybrid retrieval** — vector search (LanceDB) + BM25 (LanceDB FTS) run in parallel, are fused with Reciprocal Rank Fusion, expanded through the project graph (callers/callees/type-refs), and reranked with a cross-encoder.
- **Project graph** — an in-process `graphology` multi-graph stitches repos together (imports, calls, inheritance, type-refs) with Louvain community detection, so retrieval can surface "the auth subsystem" instead of four scattered files.
- **Cross-repo edge detection** — 14 deterministic strategies (shared types, Kafka, HTTP, gRPC, databases, env vars, npm/workspace deps, k8s, docker-compose, proto, Redis, S3, shared constants) plus an LLM-inferred knowledge edge layer.
- **Incremental by default** — SHA-based skip checks, mtime/size/content-hash file diffs, chunk-level embedding reuse, and per-repo `index_meta.json` mean indexing on every pipeline run is cheap; nothing re-indexes from scratch.
- **Six embedding providers** — Codestral, Voyage, OpenAI, Ollama, Gemini OAuth, OpenAI-compatible, plus `auto`. **Four rerankers** — Ollama (default, Qwen3-Reranker), Cohere, Voyage, OpenAI-compatible, plus `none`.
- **LLM-driven where it matters** — repo profiling, knowledge edge inference, project graph generation, and RAG evaluation all route through `@anvil/agent-core` (shared router, retries, cost ledger).
- **Structural hashing** — `computeStructuralHash` canonicalizes source (strip comments, collapse whitespace, normalize identifiers) for chunk dedup and is shared with `@anvil/memory-core` for memory drift detection.

## One consumer

`@esankhan3/code-search-mcp` exposes the retriever as MCP tools. `knowledge-core` itself has no MCP or CLI coupling — it's a pure indexing + retrieval library.

## Quick start

```ts
import { KnowledgeIndexer, getRetriever } from "@anvil/knowledge-core";

// Index once — incremental thereafter.
const indexer = new KnowledgeIndexer({ project: "space-tourism" });
await indexer.indexProject();

// Retrieve — vector + BM25 + 1-hop graph + cross-encoder rerank.
const retriever = await getRetriever("space-tourism");
const result = await retriever.retrieve(
  "where do we validate booking seat tiers?",
);

console.log(result.chunks.length, "chunks"); // ranked, deduped
console.log(result.graphContext); // related symbols
console.log(result.totalTokens); // budgeted
```

## Storage layout

```
~/.anvil/knowledge-base/<project>/
  chunks.json                    # canonical chunks (consumed by embedder)
  deleted_files.json             # incremental embed cleanup
  system_graph_v2.json           # merged project graph
  PROJECT_GRAPH.json             # LLM-generated semantic graph
  PROJECT_SUMMARY.md             # human-readable companion
  lancedb/                       # vector store
  <repo>/
    profile.json                 # cached RepoProfile
    graph.json                   # per-repo AST graph
    GRAPH_REPORT.md              # quality report
    index_meta.json              # { lastIndexedSha, files, chunkCount }
```

Everything lives on disk, is inspectable, and is git-friendly where it makes sense (project graph + summary).

## Docs in this package

| File              | Purpose                                                                                                    |
| ----------------- | ---------------------------------------------------------------------------------------------------------- |
| `README.md`       | Feature tour, usage example, philosophy, status.                                                           |
| `OVERVIEW.md`     | This file — high-level summary and entry point.                                                            |
| `ARCHITECTURE.md` | Module map, type surface, config, and per-module reference.                                                |
| `FLOW.md`         | Sequence-style walkthroughs of indexing, retrieval, profiling, service mesh, and project graph generation. |
| `CLAUDE.md`       | Guidance for Claude Code when working inside this package.                                                 |

## Status

Stable: chunking, AST graph, hybrid retrieval, incremental indexing, six embedders, four rerankers, fourteen cross-repo strategies, project graph, structural hashing. In flight: richer graph queries and a deeper RAG-eval harness.

Part of [Anvil](../../) — the AI development pipeline.
