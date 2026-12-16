import { describe, it } from "node:test";
import assert from "node:assert/strict";

import { HybridRetriever } from "../retriever.ts";
import type { CodeChunk, EmbeddingProvider, ScoredChunk } from "../types.ts";
import type { VectorStore } from "../vector-store.ts";

function chunk(id: string, filePath: string, entityName: string): CodeChunk {
  return {
    id,
    filePath,
    repoName: "repo",
    project: "project",
    startLine: 1,
    endLine: 3,
    content: `function ${entityName}() {}`,
    contextPrefix: `// File: ${filePath}`,
    contextualizedContent: `// File: ${filePath}\nfunction ${entityName}() {}`,
    embedText: `file:${filePath}\nname:${entityName}`,
    language: "typescript",
    entityType: "function",
    entityName,
    tokens: 10,
    imports: [],
    exports: [entityName],
  };
}

const hybridChunk = chunk("a", "src/a.ts", "getUserById");
const vectorOnlyChunk = chunk("b", "src/b.ts", "findUser");
const lexicalOnlyChunk = chunk("c", "src/c.ts", "ERR_MODULE_NOT_FOUND");
const kbChunk = {
  ...chunk("kb", "runbook.md", "runbook"),
  repoName: "docs",
  entityType: "module" as const,
  content: "billing outage runbook",
  isKnowledgeBase: true,
};

class FakeEmbedder implements EmbeddingProvider {
  readonly name = "fake";
  readonly dimensions = 3;
  async embed(): Promise<number[][]> {
    return [[1, 0, 0]];
  }
  async embedSingle(): Promise<number[]> {
    return [1, 0, 0];
  }
}

function fakeStore(): VectorStore {
  return {
    vectorSearch: async (): Promise<ScoredChunk[]> => [
      { chunk: hybridChunk, score: 0.9, source: "vector", semanticScore: 0.9 },
      {
        chunk: vectorOnlyChunk,
        score: 0.7,
        source: "vector",
        semanticScore: 0.7,
      },
    ],
    fullTextSearch: async (): Promise<ScoredChunk[]> => [
      { chunk: hybridChunk, score: 0.8, source: "bm25", lexicalScore: 0.8 },
      {
        chunk: lexicalOnlyChunk,
        score: 0.75,
        source: "bm25",
        lexicalScore: 0.75,
      },
    ],
    astSearch: async (): Promise<ScoredChunk[]> => [
      {
        chunk: hybridChunk,
        score: 0.85,
        source: "ast",
        astScore: 0.85,
        explanation: "AST structural match: calls:fetch",
      },
    ],
    getChunksByEntity: async (): Promise<ScoredChunk[]> => [],
  } as unknown as VectorStore;
}

describe("HybridRetriever hybrid provenance", () => {
  it("marks vector+BM25 overlap as hybrid with subscores", async () => {
    const retriever = new HybridRetriever(
      fakeStore(),
      new FakeEmbedder(),
      null,
      {
        maxChunks: 5,
        maxTokens: 500,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
      },
      null,
      null,
    );

    const result = await retriever.retrieve("getUserById", {
      mode: "vector+bm25",
      maxChunks: 5,
    });
    const top = result.chunks.find((sc) => sc.chunk.id === hybridChunk.id);

    assert.ok(top);
    assert.equal(top.source, "hybrid");
    assert.equal(top.semanticScore, 0.9);
    assert.equal(top.lexicalScore, 0.8);
    assert.match(top.explanation ?? "", /semantic=0\.900/);
    assert.match(top.explanation ?? "", /lexical=0\.800/);
  });

  it("caps lexical-only scores in hybrid mode but not exact mode", async () => {
    const lexical = { ...lexicalOnlyChunk, id: "lexical-high" };
    const store = {
      ...fakeStore(),
      vectorSearch: async (): Promise<ScoredChunk[]> => [],
      fullTextSearch: async (): Promise<ScoredChunk[]> => [
        { chunk: lexical, score: 0.92, source: "bm25", lexicalScore: 0.92 },
      ],
    } as unknown as VectorStore;
    const retriever = new HybridRetriever(
      store,
      new FakeEmbedder(),
      null,
      {
        maxChunks: 5,
        maxTokens: 500,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
      },
      null,
      null,
    );

    const hybrid = await retriever.retrieve("ERR_MODULE_NOT_FOUND", {
      mode: "vector+bm25",
      maxChunks: 5,
    });
    const exact = await retriever.retrieve("ERR_MODULE_NOT_FOUND", {
      mode: "bm25",
      maxChunks: 5,
    });

    assert.equal(hybrid.chunks[0].source, "bm25");
    assert.equal(hybrid.chunks[0].score, 0.25);
    assert.match(hybrid.chunks[0].explanation ?? "", /capped/);
    assert.equal(exact.chunks[0].score, 0.92);
  });

  it("keeps per-file diversity before overflow in hybrid candidates", async () => {
    const sameFile = ["one", "two", "three"].map((name, index) => ({
      chunk: {
        ...chunk(`same-${index}`, "src/same.ts", name),
        id: `same-${index}`,
      },
      score: 0.9 - index * 0.01,
      source: "bm25" as const,
      lexicalScore: 0.9 - index * 0.01,
    }));
    const otherFile = {
      chunk: chunk("other", "src/other.ts", "other"),
      score: 0.5,
      source: "bm25" as const,
      lexicalScore: 0.5,
    };
    const store = {
      ...fakeStore(),
      vectorSearch: async (): Promise<ScoredChunk[]> => [],
      fullTextSearch: async (): Promise<ScoredChunk[]> => [
        ...sameFile,
        otherFile,
      ],
    } as unknown as VectorStore;
    const retriever = new HybridRetriever(
      store,
      new FakeEmbedder(),
      null,
      {
        maxChunks: 3,
        maxTokens: 500,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
      },
      null,
      null,
    );

    const result = await retriever.retrieve("identifier", {
      mode: "vector+bm25",
      maxChunks: 3,
    });

    assert.deepEqual(
      result.chunks.map((sc) => sc.chunk.id),
      ["same-0", "same-1", "other"],
    );
  });

  it("preserves retrieval provenance when reranker is used", async () => {
    const reranker = {
      rerank: async () => [{ index: 0, score: 0.77 }],
    };
    const retriever = new HybridRetriever(
      fakeStore(),
      new FakeEmbedder(),
      null,
      {
        maxChunks: 5,
        maxTokens: 500,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
      },
      reranker,
      null,
    );

    const result = await retriever.retrieve("getUserById", {
      mode: "vector+bm25",
      maxChunks: 5,
    });

    assert.equal(result.chunks.length, 1);
    assert.equal(result.chunks[0].source, "hybrid");
    assert.equal(result.chunks[0].semanticScore, 0.9);
    assert.equal(result.chunks[0].lexicalScore, 0.8);
    assert.equal(result.chunks[0].rerankScore, 0.77);
    assert.match(result.chunks[0].explanation ?? "", /Reranked score 0\.770/);
  });

  it("uses indexed AST search mode without vector or BM25 retrieval", async () => {
    let vectorCalled = false;
    let bm25Called = false;
    const store = {
      ...fakeStore(),
      vectorSearch: async () => {
        vectorCalled = true;
        return [];
      },
      fullTextSearch: async () => {
        bm25Called = true;
        return [];
      },
    } as unknown as VectorStore;

    const retriever = new HybridRetriever(
      store,
      new FakeEmbedder(),
      null,
      {
        maxChunks: 5,
        maxTokens: 500,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
      },
      null,
      null,
    );

    const result = await retriever.retrieve("functions calling fetch", {
      mode: "ast",
      maxChunks: 5,
    });

    assert.equal(vectorCalled, false);
    assert.equal(bm25Called, false);
    assert.equal(result.chunks[0].source, "ast");
    assert.equal(result.chunks[0].astScore, 0.85);
  });

  it("includes knowledge-base chunks by default and excludes them when requested", async () => {
    const store = {
      ...fakeStore(),
      vectorSearch: async (): Promise<ScoredChunk[]> => [
        { chunk: kbChunk, score: 0.95, source: "vector", semanticScore: 0.95 },
        {
          chunk: vectorOnlyChunk,
          score: 0.7,
          source: "vector",
          semanticScore: 0.7,
        },
      ],
      fullTextSearch: async (): Promise<ScoredChunk[]> => [],
    } as unknown as VectorStore;
    const retriever = new HybridRetriever(
      store,
      new FakeEmbedder(),
      null,
      {
        maxChunks: 5,
        maxTokens: 500,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
      },
      null,
      null,
    );

    const withKb = await retriever.retrieve("billing outage", {
      mode: "vector",
      maxChunks: 5,
    });
    const withoutKb = await retriever.retrieve("billing outage", {
      mode: "vector",
      maxChunks: 5,
      includeKnowledgeBases: false,
    });

    assert.ok(withKb.chunks.some((sc) => sc.chunk.repoName === "docs"));
    assert.ok(!withoutKb.chunks.some((sc) => sc.chunk.repoName === "docs"));
    assert.ok(
      withoutKb.chunks.some((sc) => sc.chunk.id === vectorOnlyChunk.id),
    );
  });
});
