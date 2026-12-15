/**
 * Gold Standard Hybrid Retriever — 4-phase pipeline from
 * "Scalable Code Search Architectures" (2026).
 *
 * Phase 1: Vector ⫽ BM25 (parallel retrieval)
 * Phase 2: RRF fusion → single ranked list
 * Phase 3: AST tripartite expansion from top fused seeds → direct chunk lookup
 * Phase 4: Cross-encoder reranking via Ollama (or Cohere/Voyage)
 */

import type {
  ScoredChunk,
  RetrievalResult,
  EmbeddingProvider,
} from "./types.ts";
import type { VectorStore } from "./vector-store.ts";
import type { ProjectGraphBuilder } from "./project-graph-builder-core.ts";
import type { Reranker } from "./reranker.ts";
import type { QueryRouter } from "./query-router.ts";
import { classifyQuery, extractLexicalTokens } from "./query-classifier.ts";

export type RetrievalMode =
  | "vector"
  | "bm25"
  | "vector+bm25"
  | "vector+graph"
  | "vector+bm25+graph"
  | "ast";

// Query embedding LRU cache — avoids re-embedding repeated queries
const queryEmbeddingCache = new Map<
  string,
  { embedding: number[]; timestamp: number }
>();
const CACHE_MAX_SIZE = 128;
const CACHE_TTL_MS = 10 * 60 * 1000; // 10 minutes

function getCachedEmbedding(query: string): number[] | null {
  const entry = queryEmbeddingCache.get(query);
  if (!entry) return null;
  if (Date.now() - entry.timestamp > CACHE_TTL_MS) {
    queryEmbeddingCache.delete(query);
    return null;
  }
  return entry.embedding;
}

function cacheEmbedding(query: string, embedding: number[]): void {
  if (queryEmbeddingCache.size >= CACHE_MAX_SIZE) {
    // Evict oldest entry
    const oldest = queryEmbeddingCache.keys().next().value;
    if (oldest !== undefined) queryEmbeddingCache.delete(oldest);
  }
  queryEmbeddingCache.set(query, { embedding, timestamp: Date.now() });
}

export class HybridRetriever {
  // Expose for testing/debugging
  readonly vectorStore: VectorStore;
  readonly embedder: EmbeddingProvider;
  readonly graph: ProjectGraphBuilder | null;

  constructor(
    vectorStore: VectorStore,
    embedder: EmbeddingProvider,
    graph: ProjectGraphBuilder | null,
    private config: {
      maxChunks: number;
      maxTokens: number;
      hybridWeights: { vector: number; bm25: number; graph: number };
    },
    private reranker: Reranker | null = null,
    private queryRouter: QueryRouter | null = null,
  ) {
    this.vectorStore = vectorStore;
    this.embedder = embedder;
    this.graph = graph;
  }

  async retrieve(
    query: string,
    opts?: {
      repos?: string[];
      repoFilter?: string[];
      maxChunks?: number;
      maxTokens?: number;
      mode?: RetrievalMode;
      includeKnowledgeBases?: boolean;
    },
  ): Promise<RetrievalResult> {
    const maxChunks = opts?.maxChunks ?? this.config.maxChunks;
    const maxTokens = opts?.maxTokens ?? this.config.maxTokens;
    const mode = opts?.mode ?? "vector+bm25+graph";
    const includeKnowledgeBases = opts?.includeKnowledgeBases ?? true;

    // Query classification (WS-5) — adaptive weights based on query type
    const classification = classifyQuery(query);
    const adaptiveWeights = classification.weights;

    const useVector = mode !== "bm25";
    const useBm25 =
      mode === "bm25" || mode === "vector+bm25" || mode === "vector+bm25+graph";
    const useGraph = mode === "vector+graph" || mode === "vector+bm25+graph";

    // Repo filter — use query router (WS-8) if no explicit filter
    let filterRepos = opts?.repoFilter ?? opts?.repos;
    if (!filterRepos && this.queryRouter) {
      try {
        const routeResult = await this.queryRouter.route(query);
        if (routeResult.strategy === "filtered") {
          filterRepos = routeResult.repos;
        }
      } catch {
        // Routing failed — search all repos
      }
    }
    const esc = (value: string) => value.replace(/'/g, "''");
    const filter = filterRepos
      ? `repoName IN (${filterRepos.map((r) => `'${esc(r)}'`).join(",")})`
      : undefined;

    if (mode === "ast") {
      const astResults = filterKnowledgeBaseResults(
        await this.vectorStore.astSearch(query, maxChunks * 3, filter),
        includeKnowledgeBases,
      );
      const selected = packWithinBudget(astResults, maxTokens, maxChunks);
      return {
        chunks: selected,
        graphContext: dirtyContext(selected),
        totalTokens: sumTokens(selected),
        query,
      };
    }

    // ---------------------------------------------------------------
    // Phase 1 — Parallel retrieval (fetch 50 from each)
    // ---------------------------------------------------------------
    let queryEmbedding: number[] | null = null;
    if (useVector) {
      // Check embedding cache first (WS-7 optimization)
      queryEmbedding = getCachedEmbedding(query);
      if (!queryEmbedding) {
        queryEmbedding = await this.embedder.embedSingle(query);
        cacheEmbedding(query, queryEmbedding);
      }
    }

    let [vectorResults, bm25Results] = await Promise.all([
      useVector && queryEmbedding
        ? this.vectorStore.vectorSearch(queryEmbedding, {
            limit: includeKnowledgeBases ? 50 : 100,
            filter,
          })
        : Promise.resolve([] as ScoredChunk[]),
      useBm25
        ? this.vectorStore.fullTextSearch(
            lexicalQuery(query, classification.shouldUseTrigram),
            includeKnowledgeBases ? 50 : 100,
            filter,
          )
        : Promise.resolve([] as ScoredChunk[]),
    ]);

    vectorResults = filterKnowledgeBaseResults(
      vectorResults,
      includeKnowledgeBases,
    );
    bm25Results = filterKnowledgeBaseResults(
      bm25Results,
      includeKnowledgeBases,
    );

    for (const result of vectorResults) {
      result.semanticScore = result.score;
      result.explanation ??= "Vector semantic similarity";
    }

    // Single-source shortcuts — no fusion needed
    if (mode === "vector") {
      const selected = packWithinBudget(vectorResults, maxTokens, maxChunks);
      return {
        chunks: selected,
        graphContext: dirtyContext(selected),
        totalTokens: sumTokens(selected),
        query,
      };
    }
    if (mode === "bm25") {
      const selected = packWithinBudget(bm25Results, maxTokens, maxChunks);
      return {
        chunks: selected,
        graphContext: dirtyContext(selected),
        totalTokens: sumTokens(selected),
        query,
      };
    }

    // ---------------------------------------------------------------
    // Phase 2 — RRF fusion FIRST (before graph expansion)
    // ---------------------------------------------------------------
    // Use adaptive weights from query classification, falling back to config defaults
    const wV = adaptiveWeights.vector ?? this.config.hybridWeights.vector;
    const wB = adaptiveWeights.bm25 ?? this.config.hybridWeights.bm25;
    const retrievalSets: ScoredChunk[][] = [];
    const weights: number[] = [];
    if (vectorResults.length > 0) {
      retrievalSets.push(vectorResults);
      weights.push(wV);
    }
    if (bm25Results.length > 0) {
      retrievalSets.push(bm25Results);
      weights.push(wB);
    }

    const fused =
      retrievalSets.length > 1
        ? reciprocalRankFusion(retrievalSets, weights)
        : (retrievalSets[0] ?? []);

    // ---------------------------------------------------------------
    // Phase 3 — AST tripartite expansion from fused seeds
    // ---------------------------------------------------------------
    let astChunks: ScoredChunk[] = [];
    if (useGraph && this.graph) {
      // 3a. Diversified seed selection from FUSED results (not vector-only)
      const seedNodeIds = this.resolveFusedSeeds(fused, 5);

      if (seedNodeIds.length > 0) {
        // 3b. Tripartite expansion: dependencies + dependents + definitions (depth=1)
        const expandedNodeIds = this.tripartiteExpand(seedNodeIds);

        if (expandedNodeIds.length > 0) {
          // 3c. Direct chunk lookup (no BM25 re-search)
          const lookups = expandedNodeIds.map((nodeId) => {
            const parts = nodeId.split("::");
            // "repoName::filePath::entityName" → 3 parts
            if (parts.length >= 3) {
              return {
                repoName: parts[0],
                filePath: parts[1],
                entityName: parts.slice(2).join("::"),
              };
            }
            // "repoName::filePath" → 2 parts (module node)
            return { repoName: parts[0], filePath: parts.slice(1).join("::") };
          });

          astChunks = await this.vectorStore.getChunksByEntity(lookups);
        }
      }
    }

    // ---------------------------------------------------------------
    // Phase 4 — Cross-encoder reranking
    // ---------------------------------------------------------------
    // Combine top-15 RRF + AST expanded chunks, deduplicate
    const candidatePool = deduplicateChunks([
      ...fused.slice(0, 15),
      ...astChunks,
    ]);

    let finalChunks: ScoredChunk[];

    if (this.reranker && candidatePool.length > 1) {
      try {
        const documents = candidatePool.map(
          (sc) =>
            sc.chunk.embedText ||
            sc.chunk.contextualizedContent ||
            sc.chunk.content,
        );
        const ranked = await this.reranker.rerank(query, documents, maxChunks);
        finalChunks = ranked.map((r) => ({
          ...candidatePool[r.index],
          score: r.score,
          rerankScore: r.score,
          explanation: withExplanation(
            candidatePool[r.index],
            `Reranked score ${r.score.toFixed(3)}`,
          ),
        }));
      } catch {
        // Reranker failed (Ollama down, timeout) — fall back to RRF order
        finalChunks = candidatePool;
      }
    } else {
      finalChunks = candidatePool;
    }

    finalChunks = applyHybridGuardrails(
      finalChunks,
      maxChunks,
      mode === "vector+bm25+graph" || mode === "vector+bm25",
    );

    // Budget-constrained selection
    const selected = packWithinBudget(finalChunks, maxTokens, maxChunks);

    // Graph context (architecture summary for LLM prompt)
    const baseGraphContext =
      useGraph && this.graph ? (this.graph.exportForPrompt(2000) ?? "") : "";
    const staleContext = dirtyContext(selected);
    const graphContext = [staleContext, baseGraphContext]
      .filter(Boolean)
      .join("\n\n");

    return {
      chunks: selected,
      graphContext,
      totalTokens: sumTokens(selected),
      query,
    };
  }

  // ---------------------------------------------------------------
  // Seed resolution: map chunk entities to graph node IDs
  // ---------------------------------------------------------------
  private resolveFusedSeeds(fused: ScoredChunk[], maxSeeds: number): string[] {
    if (!this.graph) return [];
    const g = this.graph.getGraph();
    const seenFiles = new Set<string>();
    const nodeIds: string[] = [];

    for (const sc of fused) {
      if (nodeIds.length >= maxSeeds) break;
      const { repoName, entityName, filePath } = sc.chunk;
      if (!entityName) continue;
      if (seenFiles.has(filePath)) continue; // diversify across files
      seenFiles.add(filePath);

      const baseName = entityName.replace(/\$\d+$/, "");

      // Try exact: repoName::filePath::entityName
      const exactId = `${repoName}::${filePath}::${baseName}`;
      if (g.hasNode(exactId)) {
        nodeIds.push(exactId);
        continue;
      }

      const exactIdOrig = `${repoName}::${filePath}::${entityName}`;
      if (g.hasNode(exactIdOrig)) {
        nodeIds.push(exactIdOrig);
        continue;
      }

      // Fallback: search by label in same repo
      let found = false;
      g.forEachNode((nodeId: string, attrs: any) => {
        if (!found && attrs.repo === repoName && attrs.label === baseName) {
          nodeIds.push(nodeId);
          found = true;
        }
      });
    }

    return nodeIds;
  }

  // ---------------------------------------------------------------
  // Tripartite expansion: dependencies + dependents + definitions
  // ---------------------------------------------------------------
  private tripartiteExpand(seedNodeIds: string[]): string[] {
    if (!this.graph) return [];
    const g = this.graph.getGraph();
    const expanded = new Set<string>();
    const seedSet = new Set(seedNodeIds);

    for (const seed of seedNodeIds) {
      if (!g.hasNode(seed)) continue;

      // Dependencies (outgoing: imports, calls, uses, type-ref)
      g.forEachOutEdge(
        seed,
        (_edge: string, attrs: any, _src: string, tgt: string) => {
          const conf = attrs.confidence ?? 0.8;
          if (conf >= 0.7 && attrs.type !== "contains" && !seedSet.has(tgt)) {
            expanded.add(tgt);
          }
        },
      );

      // Dependents (incoming: who calls/imports/uses this entity)
      g.forEachInEdge(seed, (_edge: string, attrs: any, src: string) => {
        const conf = attrs.confidence ?? 0.8;
        if (conf >= 0.7 && attrs.type !== "contains" && !seedSet.has(src)) {
          expanded.add(src);
        }
      });
    }

    // Filter out module/package nodes — we want entity chunks
    return [...expanded].filter((nodeId) => {
      const type = g.getNodeAttributes(nodeId)?.type;
      return type !== "module" && type !== "package";
    });
  }
}

// ---------------------------------------------------------------------------
// Reciprocal Rank Fusion
// ---------------------------------------------------------------------------

function reciprocalRankFusion(
  resultSets: ScoredChunk[][],
  weights: number[],
  k: number = 60,
): ScoredChunk[] {
  const scoreMap = new Map<
    string,
    {
      chunk: ScoredChunk["chunk"];
      score: number;
      semanticScore?: number;
      lexicalScore?: number;
      graphScore?: number;
      sources: Set<ScoredChunk["source"]>;
      matchedSignals: string[];
    }
  >();

  for (let setIdx = 0; setIdx < resultSets.length; setIdx++) {
    const results = resultSets[setIdx];
    const weight = weights[setIdx] ?? 1;

    for (let rank = 0; rank < results.length; rank++) {
      const sc = results[rank];
      const { chunk } = sc;
      const rrfScore = weight * (1 / (k + rank + 1));
      const existing = scoreMap.get(chunk.id);
      if (existing) {
        existing.score += rrfScore;
        mergeScoreMetadata(existing, sc);
      } else {
        scoreMap.set(chunk.id, {
          chunk,
          score: rrfScore,
          semanticScore: sc.semanticScore,
          lexicalScore: sc.lexicalScore,
          graphScore: sc.graphScore,
          sources: new Set([sc.source]),
          matchedSignals: [...(sc.matchedSignals ?? [])],
        });
      }
    }
  }

  return Array.from(scoreMap.values())
    .map((entry) => {
      const isHybrid = entry.sources.has("vector") && entry.sources.has("bm25");
      const score = isHybrid ? entry.score * 1.1 : entry.score;
      return {
        ...entry,
        score,
        source: isHybrid
          ? ("hybrid" as const)
          : (entry.sources.values().next().value ?? ("fused" as const)),
      };
    })
    .sort(
      (a, b) =>
        b.score - a.score ||
        a.chunk.filePath.localeCompare(b.chunk.filePath) ||
        a.chunk.startLine - b.chunk.startLine,
    )
    .map(
      ({
        chunk,
        score,
        source,
        semanticScore,
        lexicalScore,
        graphScore,
        matchedSignals,
      }) => ({
        chunk,
        score,
        source,
        semanticScore,
        lexicalScore,
        graphScore,
        matchedSignals,
        explanation: explainSource(
          source,
          semanticScore,
          lexicalScore,
          graphScore,
        ),
      }),
    );
}

function mergeScoreMetadata(
  target: {
    semanticScore?: number;
    lexicalScore?: number;
    graphScore?: number;
    sources: Set<ScoredChunk["source"]>;
    matchedSignals: string[];
  },
  sc: ScoredChunk,
): void {
  target.sources.add(sc.source);
  if (sc.semanticScore !== undefined)
    target.semanticScore = Math.max(
      target.semanticScore ?? 0,
      sc.semanticScore,
    );
  if (sc.lexicalScore !== undefined)
    target.lexicalScore = Math.max(target.lexicalScore ?? 0, sc.lexicalScore);
  if (sc.graphScore !== undefined)
    target.graphScore = Math.max(target.graphScore ?? 0, sc.graphScore);
  for (const signal of sc.matchedSignals ?? []) {
    if (!target.matchedSignals.includes(signal))
      target.matchedSignals.push(signal);
  }
}

function explainSource(
  source: ScoredChunk["source"],
  semanticScore?: number,
  lexicalScore?: number,
  graphScore?: number,
): string {
  const parts = [
    semanticScore !== undefined ? `semantic=${semanticScore.toFixed(3)}` : null,
    lexicalScore !== undefined ? `lexical=${lexicalScore.toFixed(3)}` : null,
    graphScore !== undefined ? `graph=${graphScore.toFixed(3)}` : null,
  ]
    .filter(Boolean)
    .join(", ");
  return parts ? `${source} retrieval (${parts})` : `${source} retrieval`;
}

function withExplanation(sc: ScoredChunk, note: string): string {
  return sc.explanation ? `${sc.explanation}; ${note}` : note;
}

function lexicalQuery(query: string, shouldUseTrigram: boolean): string {
  if (!shouldUseTrigram) return query;
  const tokens = extractLexicalTokens(query);
  return tokens.length > 0 ? tokens.join(" ") : query;
}

function applyHybridGuardrails(
  chunks: ScoredChunk[],
  maxChunks: number,
  hybridMode: boolean,
): ScoredChunk[] {
  const adjusted = chunks.map((sc) => {
    if (!hybridMode || sc.source !== "bm25") return sc;
    const cappedScore = Math.min(sc.score, 0.25);
    return {
      ...sc,
      score: cappedScore,
      explanation: withExplanation(
        sc,
        "lexical-only score capped in hybrid mode",
      ),
    };
  });
  const firstPass: ScoredChunk[] = [];
  const overflow: ScoredChunk[] = [];
  const perFile = new Map<string, number>();
  for (const sc of adjusted) {
    const key = `${sc.chunk.repoName}/${sc.chunk.filePath}`;
    const count = perFile.get(key) ?? 0;
    if (count < 2) {
      firstPass.push(sc);
      perFile.set(key, count + 1);
    } else {
      overflow.push(sc);
    }
  }
  return [...firstPass, ...overflow].slice(
    0,
    Math.max(maxChunks * 3, maxChunks),
  );
}

// ---------------------------------------------------------------------------
// Deduplication
// ---------------------------------------------------------------------------

function deduplicateChunks(chunks: ScoredChunk[]): ScoredChunk[] {
  const seen = new Set<string>();
  const result: ScoredChunk[] = [];
  for (const sc of chunks) {
    if (seen.has(sc.chunk.id)) continue;
    seen.add(sc.chunk.id);
    result.push(sc);
  }
  return result;
}

// ---------------------------------------------------------------------------
// Budget-constrained packing
// ---------------------------------------------------------------------------

function packWithinBudget(
  chunks: ScoredChunk[],
  maxTokens: number,
  maxChunks?: number,
): ScoredChunk[] {
  const selected: ScoredChunk[] = [];
  let totalTokens = 0;

  for (const sc of chunks) {
    if (maxChunks && selected.length >= maxChunks) break;
    if (totalTokens + sc.chunk.tokens > maxTokens) break;
    selected.push(sc);
    totalTokens += sc.chunk.tokens;
  }

  return selected;
}

function sumTokens(chunks: ScoredChunk[]): number {
  return chunks.reduce((sum, sc) => sum + sc.chunk.tokens, 0);
}

function dirtyContext(chunks: ScoredChunk[]): string {
  const dirtyFiles = [
    ...new Set(
      chunks
        .filter((sc) => sc.chunk.dirty)
        .map((sc) => `${sc.chunk.repoName}/${sc.chunk.filePath}`),
    ),
  ];
  if (dirtyFiles.length === 0) return "";
  return `Warning: Some retrieved chunks may be stale because their files changed and re-indexing is pending: ${dirtyFiles.join(", ")}`;
}

function filterKnowledgeBaseResults(
  chunks: ScoredChunk[],
  includeKnowledgeBases: boolean,
): ScoredChunk[] {
  if (includeKnowledgeBases) return chunks;
  return chunks.filter((sc) => !isKnowledgeBaseChunk(sc.chunk));
}

function isKnowledgeBaseChunk(chunk: ScoredChunk["chunk"]): boolean {
  return chunk.isKnowledgeBase === true || chunk.repoName.startsWith("kb:");
}
