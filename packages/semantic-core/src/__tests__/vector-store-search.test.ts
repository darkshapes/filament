import { describe, it } from "node:test";
import assert from "node:assert/strict";

import { VectorStore } from "../vector-store.js";

interface Row {
  id: string;
  content: string;
  filePath?: string;
  repoName?: string;
  project?: string;
  contextualizedContent?: string;
  contextPrefix?: string;
  embedText?: string;
  entityType?: string;
  entityName?: string;
  parentEntity?: string;
  language?: string;
  startLine?: number;
  endLine?: number;
  tokens?: number;
  _relevance_score?: number;
}

function row(overrides: Row): Row {
  return {
    filePath: `${overrides.id}.ts`,
    repoName: "repo",
    project: "project",
    contextualizedContent: overrides.content,
    contextPrefix: "",
    embedText: overrides.content,
    entityType: "function",
    entityName: overrides.id,
    parentEntity: "",
    language: "typescript",
    startLine: 1,
    endLine: 1,
    tokens: 10,
    ...overrides,
  };
}

function queryBuilder(rows: Row[]) {
  return {
    limit: () => queryBuilder(rows),
    where: () => queryBuilder(rows),
    select: () => queryBuilder(rows),
    toArray: async () => rows,
  };
}

function storeWithRows(rows: Row[]): VectorStore {
  const store = new VectorStore("unused");
  (store as unknown as { table: unknown }).table = {
    search: () => queryBuilder(rows),
    query: () => queryBuilder(rows),
    filter: () => queryBuilder(rows),
  };
  return store;
}

describe("VectorStore search scoring", () => {
  it("derives differentiated BM25 scores when LanceDB relevance is absent", async () => {
    const store = storeWithRows([
      row({ id: "weak", content: "function getUserById() { return user; }" }),
      row({
        id: "strong",
        content: "getUserById getUserById getUserById exact literal helper",
      }),
    ]);

    const results = await store.fullTextSearch("getUserById", 10);
    const weak = results.find((result) => result.chunk.id === "weak");
    const strong = results.find((result) => result.chunk.id === "strong");

    assert.ok(weak);
    assert.ok(strong);
    assert.notEqual(weak.score, 0.5);
    assert.notEqual(strong.score, 0.5);
    assert.ok(
      strong.score > weak.score,
      `expected repeated exact hit ${strong.score} > weak hit ${weak.score}`,
    );
    assert.equal(strong.lexicalScore, strong.score);
  });

  it("preserves native LanceDB relevance when it is stronger than derived score", async () => {
    const store = storeWithRows([
      row({
        id: "native",
        content: "minor token overlap only",
        _relevance_score: 0.99,
      }),
    ]);

    const results = await store.fullTextSearch("missing token", 10);

    assert.equal(results[0].score, 0.99);
    assert.equal(results[0].lexicalScore, 0.99);
  });

  it("finds indexed structural AST matches for calls, imports, extends, and patterns", async () => {
    const store = storeWithRows([
      row({
        id: "load",
        entityType: "function",
        entityName: "load",
        content: 'export function load() { return fetch("/api/users"); }',
      }),
      row({
        id: "react-import",
        entityType: "import",
        entityName: "react",
        content: 'import React from "react";',
      }),
      row({
        id: "repo",
        entityType: "class",
        entityName: "UserRepo",
        content: "export class UserRepo extends BaseRepo {}",
      }),
      row({
        id: "log",
        entityType: "function",
        entityName: "logIt",
        content: "function logIt(message) { console.log(message); }",
      }),
      row({
        id: "plain",
        entityType: "function",
        entityName: "plain",
        content: "function plain() { return 1; }",
      }),
    ]);

    const calls = await store.astSearch("functions calling fetch", 10);
    const imports = await store.astSearch("imports from react", 10);
    const extendsMatches = await store.astSearch(
      "classes extends BaseRepo",
      10,
    );
    const patterns = await store.astSearch("console.log($MSG)", 10);

    assert.equal(calls[0].chunk.id, "load");
    assert.ok(calls[0].matchedSignals?.includes("kind:function"));
    assert.ok(calls[0].matchedSignals?.includes("calls:fetch"));
    assert.equal(imports[0].chunk.id, "react-import");
    assert.ok(imports[0].matchedSignals?.includes("imports:react"));
    assert.equal(extendsMatches[0].chunk.id, "repo");
    assert.ok(extendsMatches[0].matchedSignals?.includes("extends:baserepo"));
    assert.equal(patterns[0].chunk.id, "log");
    assert.ok(patterns[0].matchedSignals?.includes("pattern"));
  });

  it("scans beyond the first small row window for AST matches", async () => {
    const filler = Array.from({ length: 250 }, (_, index) =>
      row({
        id: `filler-${index}`,
        content: `function filler${index}() { return ${index}; }`,
      }),
    );
    const store = storeWithRows([
      ...filler,
      row({
        id: "late-match",
        filePath: "src/late.ts",
        entityType: "function",
        entityName: "lateMatch",
        content: 'export function lateMatch() { return fetch("/late"); }',
      }),
    ]);

    const results = await store.astSearch(
      "functions calling fetch lateMatch",
      1,
    );

    assert.equal(results[0].chunk.id, "late-match");
  });

  it("returns graph provenance for direct entity lookups", async () => {
    const store = storeWithRows([
      row({
        id: "related",
        filePath: "src/related.ts",
        repoName: "repo",
        entityName: "related",
        content: "export function related() {}",
      }),
    ]);

    const results = await store.getChunksByEntity([
      { repoName: "repo", filePath: "src/related.ts", entityName: "related" },
    ]);

    assert.equal(results[0].source, "graph");
    assert.equal(results[0].graphScore, 0.75);
    assert.match(results[0].explanation ?? "", /Graph expansion/);
  });

  it("deletes only stale rows for changed files", async () => {
    const store = storeWithRows([
      row({
        id: "current",
        filePath: "src/app.ts",
        repoName: "repo",
        project: "project",
        content: "current",
      }),
      row({
        id: "stale",
        filePath: "src/app.ts",
        repoName: "repo",
        project: "project",
        content: "stale",
      }),
      row({
        id: "other-file",
        filePath: "src/other.ts",
        repoName: "repo",
        project: "project",
        content: "other",
      }),
      row({
        id: "other-project",
        filePath: "src/app.ts",
        repoName: "repo",
        project: "other",
        content: "other project",
      }),
    ]);
    const deleted: string[] = [];
    (
      store as unknown as {
        table: { delete: (filter: string) => Promise<void> };
      }
    ).table.delete = async (filter: string) => {
      deleted.push(filter);
    };

    const summary = await store.deleteFileChunksExcept(
      "project",
      [{ repoName: "repo", filePath: "src/app.ts" }],
      new Set(["current"]),
    );

    assert.deepEqual(summary, {
      filesChecked: 1,
      rowsScanned: 2,
      rowsDeleted: 1,
    });
    assert.equal(deleted.length, 1);
    assert.match(deleted[0], /stale/);
    assert.doesNotMatch(deleted[0], /current/);
    assert.doesNotMatch(deleted[0], /other-file/);
  });
});
