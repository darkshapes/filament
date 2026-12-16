// @darkshapes/semantic-core — self-contained semantic stack public API.
//
// Phase 1: types.
// Phase 2: chunking, file-walking, AST parsing, BM25/graph primitives,
//          structural hashing, workspace detection.
// Phase 3: embedders, vector store, reranker (mild-drift bucket — mcp was
//          canonical, both consumers gain the OpenAI-compatible / custom
//          provider classes).
// Deferred — `retriever.ts` and `graph-query.ts` stay in cli/mcp until
//   `project-graph-builder.ts` moves in Phase 5. (`vector-store` + `reranker`
//   landed here in Phase 3, removing two of the three blockers.)

export * from "./types.ts";
export * from "./config.ts";
export * from "./chunker.ts";
export * from "./cross-repo-detector.ts";
export * from "./file-walker.ts";
export * from "./git-diff.ts";
export * from "./graph-metrics.ts";
export * from "./query-classifier.ts";
export * from "./query-router.ts";
export * from "./semantic-edge-detector.ts";
export * from "./structural-hasher.ts";
export * from "./workspace-detector.ts";
export * from "./embedder.ts";
export * from "./vector-store.ts";
export * from "./reranker.ts";
export * from "./repo-profiler.ts";
export * from "./service-mesh-inferrer.ts";
export * from "./rag-evaluator.ts";
export * from "./ast-graph-builder.ts";
// project-graph-builder.ts re-exports the class from project-graph-builder-core.ts,
// so a single barrel entry covers both modules without duplicate-name conflicts.
export * from "./project-graph-builder.ts";
export * from "./retriever.ts";
export * from "./graph-query.ts";
export * from "./indexer.ts";
export * from "./index-file-report.ts";

// `tree-sitter-parser` exports a `computeStructuralHash` that collides with
// `structural-hasher`'s function of the same name (different signatures, used
// for different purposes). Re-export tree-sitter's public API explicitly to
// drop the colliding symbol; consumers needing it can import the file directly.
export {
  initTreeSitter,
  parseFile,
  parseFiles,
  supportedLanguages,
} from "./tree-sitter-parser.ts";
export type {
  TreeSitterEntity,
  TreeSitterImport,
  TreeSitterCallSite,
  FileParseResult,
} from "./tree-sitter-parser.ts";
