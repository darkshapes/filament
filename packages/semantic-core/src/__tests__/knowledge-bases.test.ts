import { afterEach, beforeEach, describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  mkdirSync,
  rmSync,
  writeFileSync,
  existsSync,
  statSync,
  readFileSync,
  unlinkSync,
} from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { createHash, randomBytes } from "node:crypto";

import {
  chunkRepo,
  discoverIndexTargets,
  ensureKnowledgeBaseIndexIgnore,
  getKnowledgeBasePath,
  isProjectIndexInitialized,
  KnowledgeIndexer,
  loadKnowledgeConfig,
} from "../index.ts";

function createTempDir(prefix: string): string {
  const dir = join(tmpdir(), `${prefix}-${randomBytes(6).toString("hex")}`);
  mkdirSync(dir, { recursive: true });
  return dir;
}

function cleanupDir(dir: string): void {
  if (existsSync(dir)) rmSync(dir, { recursive: true, force: true });
}

describe("attached knowledge bases", () => {
  let root: string;
  let oldFilaHome: string | undefined;

  beforeEach(() => {
    root = createTempDir("kb-test");
    oldFilaHome = process.env.FILA_HOME;
    process.env.FILA_HOME = join(root, ".fila");
  });

  afterEach(() => {
    if (oldFilaHome === undefined) delete process.env.FILA_HOME;
    else process.env.FILA_HOME = oldFilaHome;
    cleanupDir(root);
  });

  it("parses knowledge_bases from per-project config", () => {
    const docsPath = join(root, "docs");
    mkdirSync(docsPath, { recursive: true });
    const projectConfig = join(process.env.FILA_HOME!, "projects", "app");
    mkdirSync(projectConfig, { recursive: true });
    writeFileSync(
      join(projectConfig, "project.yaml"),
      [
        "knowledge:",
        "  knowledge_bases:",
        "    - name: architecture-docs",
        `      path: "${docsPath.replace(/\\/g, "/")}"`,
      ].join("\n"),
    );

    const config = loadKnowledgeConfig("app");

    assert.equal(config.knowledgeBases.length, 1);
    assert.equal(config.knowledgeBases[0].name, "architecture-docs");
    assert.equal(config.knowledgeBases[0].path, docsPath);
    assert.equal(config.knowledgeBases[0].respectIgnore, false);
  });

  it("parses camelCase, shorthand, relative paths, and sanitized names", () => {
    const projectConfig = join(process.env.FILA_HOME!, "projects", "app");
    mkdirSync(projectConfig, { recursive: true });
    mkdirSync(join(process.env.FILA_HOME!, "projects", "Docs One"), {
      recursive: true,
    });
    mkdirSync(join(projectConfig, "ops"), { recursive: true });
    writeFileSync(
      join(projectConfig, "project.yaml"),
      [
        "knowledge:",
        "  knowledgeBases:",
        "    - ../Docs One",
        '    - name: "Ops Docs!"',
        "      path: ./ops",
        "      respect_ignore: true",
      ].join("\n"),
    );

    const config = loadKnowledgeConfig("app");

    assert.deepEqual(
      config.knowledgeBases.map((kb) => kb.name),
      ["Docs-One", "Ops-Docs"],
    );
    assert.equal(
      config.knowledgeBases[0].path,
      join(process.env.FILA_HOME!, "projects", "Docs One"),
    );
    assert.equal(config.knowledgeBases[1].path, join(projectConfig, "ops"));
    assert.equal(config.knowledgeBases[0].respectIgnore, false);
    assert.equal(config.knowledgeBases[1].respectIgnore, true);
  });

  it("adds attached knowledge bases as explicitly marked index targets without requiring a kb prefix", () => {
    const projectPath = join(root, "app");
    const docsPath = join(root, "docs");
    mkdirSync(join(projectPath, ".git"), { recursive: true });
    mkdirSync(docsPath, { recursive: true });
    const config = {
      embedding: { provider: "auto" as const },
      chunking: { maxTokens: 500, contextEnrichment: "structural" as const },
      retrieval: {
        maxChunks: 8,
        maxTokens: 12000,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
        reranker: "none" as const,
      },
      autoIndex: true,
      knowledgeBases: [{ name: "docs", path: docsPath, respectIgnore: false }],
    };

    const targets = discoverIndexTargets("app", projectPath, config);

    assert.deepEqual(targets.map((target) => target.name).sort(), [
      "app",
      "docs",
    ]);
    assert.equal(
      targets.find((target) => target.name === "docs")?.language,
      "knowledge-base",
    );
    assert.equal(
      targets.find((target) => target.name === "docs")?.isKnowledgeBase,
      true,
    );
  });

  it("deduplicates knowledge-base paths and skips the current project path", () => {
    const projectPath = join(root, "app");
    const docsPath = join(root, "docs");
    mkdirSync(join(projectPath, ".git"), { recursive: true });
    mkdirSync(docsPath, { recursive: true });
    const config = {
      embedding: { provider: "auto" as const },
      chunking: { maxTokens: 500, contextEnrichment: "structural" as const },
      retrieval: {
        maxChunks: 8,
        maxTokens: 12000,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
        reranker: "none" as const,
      },
      autoIndex: true,
      knowledgeBases: [
        { name: "docs", path: docsPath, respectIgnore: false },
        { name: "docs-copy", path: docsPath, respectIgnore: false },
        { name: "self", path: projectPath, respectIgnore: false },
      ],
    };

    const targets = discoverIndexTargets("app", projectPath, config);

    assert.deepEqual(targets.map((target) => target.name).sort(), [
      "app",
      "docs",
    ]);
  });

  it("allows arbitrary knowledge-base names and disambiguates source repo name collisions", () => {
    const projectPath = join(root, "workspace");
    const sourceDocsPath = join(projectPath, "docs");
    const kbPath = join(root, "external docs with spaces");
    mkdirSync(projectPath, { recursive: true });
    mkdirSync(join(sourceDocsPath, ".git"), { recursive: true });
    mkdirSync(kbPath, { recursive: true });
    const config = {
      embedding: { provider: "auto" as const },
      chunking: { maxTokens: 500, contextEnrichment: "structural" as const },
      retrieval: {
        maxChunks: 8,
        maxTokens: 12000,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
        reranker: "none" as const,
      },
      autoIndex: true,
      knowledgeBases: [{ name: "docs", path: kbPath, respectIgnore: false }],
    };

    const targets = discoverIndexTargets("workspace", projectPath, config);

    assert.deepEqual(targets.map((target) => target.name).sort(), [
      "docs",
      "docs-2",
    ]);
    const kbTarget = targets.find((target) => target.path === kbPath);
    assert.equal(kbTarget?.name, "docs-2");
    assert.equal(kbTarget?.isKnowledgeBase, true);
  });

  it("reports project index initialization only when required artifacts exist", () => {
    const base = getKnowledgeBasePath("app");

    assert.equal(isProjectIndexInitialized("app"), false);
    mkdirSync(join(base, "lancedb"), { recursive: true });
    writeFileSync(join(base, "system_graph_v2.json"), "{}");
    assert.equal(isProjectIndexInitialized("app"), false);
    mkdirSync(join(base, "app"), { recursive: true });
    writeFileSync(join(base, "app", "index_meta.json"), "{}");

    assert.equal(isProjectIndexInitialized("app"), true);
  });

  it("checks freshness for kb repos with markdown files and encoded metadata dirs", () => {
    const projectPath = join(root, "app");
    const docsPath = join(root, "docs");
    mkdirSync(join(projectPath, ".git"), { recursive: true });
    mkdirSync(docsPath, { recursive: true });
    const docFile = join(docsPath, "runbook.md");
    const docContent = "# Runbook\n\nKeep this KB document fresh.";
    writeFileSync(docFile, docContent);
    const stat = statSync(docFile);
    const base = getKnowledgeBasePath("app");
    mkdirSync(join(base, "app"), { recursive: true });
    mkdirSync(join(base, encodeURIComponent("docs")), { recursive: true });
    const commonMeta = {
      lastIndexedSha: "non-git",
      lastIndexedAt: new Date().toISOString(),
      embeddingProvider: "pending",
      chunkCount: 0,
    };
    writeFileSync(
      join(base, "app", "index_meta.json"),
      JSON.stringify({ ...commonMeta, files: {} }),
    );
    writeFileSync(
      join(base, encodeURIComponent("docs"), "index_meta.json"),
      JSON.stringify({
        ...commonMeta,
        chunkCount: 1,
        files: {
          "runbook.md": {
            contentHash: createHash("sha256").update(docContent).digest("hex"),
            mtimeMs: stat.mtimeMs,
            size: stat.size,
            chunkCount: 1,
          },
        },
      }),
    );
    const config = {
      embedding: { provider: "auto" as const },
      chunking: { maxTokens: 500, contextEnrichment: "structural" as const },
      retrieval: {
        maxChunks: 8,
        maxTokens: 12000,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
        reranker: "none" as const,
      },
      autoIndex: true,
      knowledgeBases: [{ name: "docs", path: docsPath, respectIgnore: false }],
    };

    let freshness = new KnowledgeIndexer().checkFreshness(
      "app",
      projectPath,
      config,
    );

    assert.equal(freshness.stale, false);
    assert.equal(freshness.deleted, 0);

    writeFileSync(join(docsPath, "added.md"), "# Added later");
    freshness = new KnowledgeIndexer().checkFreshness(
      "app",
      projectPath,
      config,
    );
    assert.equal(freshness.stale, true);
    assert.equal(freshness.added, 1);

    unlinkSync(docFile);
    rmSync(join(docsPath, "added.md"));
    freshness = new KnowledgeIndexer().checkFreshness(
      "app",
      projectPath,
      config,
    );
    assert.equal(freshness.stale, true);
    assert.equal(freshness.deleted, 1);
  });

  it("creates a commented-only index.ignore for knowledge bases", () => {
    const kbRepo = join(root, "docs");
    mkdirSync(kbRepo, { recursive: true });

    assert.equal(ensureKnowledgeBaseIndexIgnore(kbRepo), true);
    assert.equal(ensureKnowledgeBaseIndexIgnore(kbRepo), false);
    const contents = readFileSync(join(kbRepo, "index.ignore"), "utf-8");

    assert.match(contents, /Knowledge-base index.ignore/);
    assert.ok(
      contents
        .split(/\r?\n/)
        .filter((line) => line.trim())
        .every((line) => line.trim().startsWith("#")),
    );
  });

  it("indexes all safe files for knowledge-base repos while normal repos still skip markdown by default", async () => {
    const normalRepo = join(root, "normal");
    const kbRepo = join(root, "docs");
    mkdirSync(normalRepo, { recursive: true });
    mkdirSync(kbRepo, { recursive: true });
    writeFileSync(
      join(normalRepo, "README.md"),
      "# should be skipped by normal repo filtering",
    );
    writeFileSync(
      join(kbRepo, "runbook.md"),
      "# Runbook\n\nThe billing outage procedure is documented here.",
    );
    writeFileSync(
      join(kbRepo, "notes.txt"),
      "Operational notes and pager rotation.",
    );
    writeFileSync(
      join(kbRepo, "contract.custom"),
      "Custom extension content should be indexed.",
    );
    writeFileSync(
      join(kbRepo, ".hidden"),
      "Hidden file content should be indexed.",
    );
    writeFileSync(join(kbRepo, "binary.bin"), Buffer.from([0, 1, 2, 3, 4]));

    const normal = await chunkRepo(normalRepo, "normal", "app", {
      maxTokens: 512,
    });
    const kb = await chunkRepo(
      kbRepo,
      "docs",
      "app",
      { maxTokens: 512 },
      undefined,
      "knowledge-base",
    );

    assert.equal(normal.chunks.length, 0);
    assert.equal(kb.changedFiles.length, 4);
    assert.ok(kb.chunks.some((chunk) => chunk.filePath === "runbook.md"));
    assert.ok(kb.chunks.some((chunk) => chunk.filePath === "notes.txt"));
    assert.ok(kb.chunks.some((chunk) => chunk.filePath === "contract.custom"));
    assert.ok(kb.chunks.some((chunk) => chunk.filePath === ".hidden"));
    assert.ok(kb.chunks.every((chunk) => chunk.isKnowledgeBase === true));
    assert.ok(!kb.chunks.some((chunk) => chunk.filePath === "binary.bin"));
  });

  it("respects knowledge-base local .gitignore and index.ignore without parent ignore inheritance", async () => {
    const projectPath = join(root, "app");
    const kbRepo = join(root, "docs");
    mkdirSync(projectPath, { recursive: true });
    mkdirSync(kbRepo, { recursive: true });
    writeFileSync(join(projectPath, ".gitignore"), "*.md\n");
    writeFileSync(join(kbRepo, ".gitignore"), "gitignored.md\nrescued.md\n");
    writeFileSync(
      join(kbRepo, "index.ignore"),
      "indexignored.md\n!rescued.md\n",
    );
    writeFileSync(join(kbRepo, "kept.md"), "# kept despite parent ignore");
    writeFileSync(join(kbRepo, "gitignored.md"), "# ignored by KB gitignore");
    writeFileSync(
      join(kbRepo, "indexignored.md"),
      "# ignored by KB index.ignore",
    );
    writeFileSync(
      join(kbRepo, "rescued.md"),
      "# force included by KB index.ignore",
    );

    const kb = await chunkRepo(
      kbRepo,
      "docs",
      "app",
      { maxTokens: 512 },
      undefined,
      "knowledge-base",
    );
    const paths = kb.chunks.map((chunk) => chunk.filePath);

    assert.ok(
      paths.includes("kept.md"),
      "parent project .gitignore must not hide KB markdown",
    );
    assert.ok(
      paths.includes("rescued.md"),
      "KB index.ignore negation should force include",
    );
    assert.ok(
      !paths.includes("gitignored.md"),
      "KB .gitignore should be respected",
    );
    assert.ok(
      !paths.includes("indexignored.md"),
      "KB index.ignore should be respected",
    );
    assert.ok(
      !paths.includes(".gitignore"),
      "KB control files should not be indexed",
    );
    assert.ok(
      !paths.includes("index.ignore"),
      "KB control files should not be indexed",
    );
  });

  it("can opt knowledge-base repos into normal ignore rules", async () => {
    const kbRepo = join(root, "docs");
    mkdirSync(kbRepo, { recursive: true });
    writeFileSync(
      join(kbRepo, "runbook.md"),
      "# skipped when respecting ignore rules",
    );
    writeFileSync(join(kbRepo, "source.ts"), "export const indexed = true;");

    const kb = await chunkRepo(
      kbRepo,
      "docs",
      "app",
      { maxTokens: 512 },
      undefined,
      "knowledge-base",
      true,
    );

    assert.ok(!kb.chunks.some((chunk) => chunk.filePath === "runbook.md"));
    assert.ok(kb.chunks.some((chunk) => chunk.filePath === "source.ts"));
  });

  it("applies parent project ignores to knowledge bases when respect_ignore is true", async () => {
    const projectPath = join(root, "app");
    const kbRepo = join(root, "docs");
    mkdirSync(join(projectPath, ".git"), { recursive: true });
    mkdirSync(kbRepo, { recursive: true });
    writeFileSync(join(projectPath, ".gitignore"), "ignored-by-parent.ts\n");
    writeFileSync(
      join(projectPath, "index.ignore"),
      "ignored-by-parent-index.ts\n",
    );
    writeFileSync(join(kbRepo, "kept.ts"), "export const kept = true;");
    writeFileSync(
      join(kbRepo, "ignored-by-parent.ts"),
      "export const ignored = true;",
    );
    writeFileSync(
      join(kbRepo, "ignored-by-parent-index.ts"),
      "export const ignoredByIndex = true;",
    );
    const config = {
      embedding: { provider: "auto" as const },
      chunking: { maxTokens: 500, contextEnrichment: "structural" as const },
      retrieval: {
        maxChunks: 8,
        maxTokens: 12000,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
        reranker: "none" as const,
      },
      autoIndex: true,
      knowledgeBases: [{ name: "docs", path: kbRepo, respectIgnore: true }],
    };

    const kbTarget = discoverIndexTargets("app", projectPath, config).find(
      (target) => target.isKnowledgeBase,
    );
    assert.ok(kbTarget);
    const kb = await chunkRepo(
      kbTarget.path,
      kbTarget.name,
      "app",
      { maxTokens: 512 },
      undefined,
      kbTarget.language,
      kbTarget.respectIgnore,
      kbTarget.parentIgnoreRoot,
    );
    const paths = kb.chunks.map((chunk) => chunk.filePath);

    assert.ok(paths.includes("kept.ts"));
    assert.ok(!paths.includes("ignored-by-parent.ts"));
    assert.ok(!paths.includes("ignored-by-parent-index.ts"));
  });

  it("merges parent and knowledge-base local ignores when respect_ignore is true", async () => {
    const projectPath = join(root, "app");
    const kbRepo = join(root, "docs");
    mkdirSync(join(projectPath, ".git"), { recursive: true });
    mkdirSync(kbRepo, { recursive: true });
    writeFileSync(join(projectPath, ".gitignore"), "ignored-by-parent.ts\n");
    writeFileSync(
      join(projectPath, "index.ignore"),
      "ignored-by-parent-index.ts\n",
    );
    writeFileSync(join(kbRepo, ".gitignore"), "ignored-by-kb.ts\n");
    writeFileSync(join(kbRepo, "index.ignore"), "ignored-by-kb-index.ts\n");
    writeFileSync(join(kbRepo, "kept.ts"), "export const kept = true;");
    writeFileSync(
      join(kbRepo, "ignored-by-parent.ts"),
      "export const ignoredByParent = true;",
    );
    writeFileSync(
      join(kbRepo, "ignored-by-parent-index.ts"),
      "export const ignoredByParentIndex = true;",
    );
    writeFileSync(
      join(kbRepo, "ignored-by-kb.ts"),
      "export const ignoredByKb = true;",
    );
    writeFileSync(
      join(kbRepo, "ignored-by-kb-index.ts"),
      "export const ignoredByKbIndex = true;",
    );
    const config = {
      embedding: { provider: "auto" as const },
      chunking: { maxTokens: 500, contextEnrichment: "structural" as const },
      retrieval: {
        maxChunks: 8,
        maxTokens: 12000,
        hybridWeights: { vector: 0.5, bm25: 0.3, graph: 0.2 },
        reranker: "none" as const,
      },
      autoIndex: true,
      knowledgeBases: [{ name: "docs", path: kbRepo, respectIgnore: true }],
    };

    const kbTarget = discoverIndexTargets("app", projectPath, config).find(
      (target) => target.isKnowledgeBase,
    );
    assert.ok(kbTarget);
    const kb = await chunkRepo(
      kbTarget.path,
      kbTarget.name,
      "app",
      { maxTokens: 512 },
      undefined,
      kbTarget.language,
      kbTarget.respectIgnore,
      kbTarget.parentIgnoreRoot,
    );
    const paths = kb.chunks.map((chunk) => chunk.filePath);

    assert.ok(paths.includes("kept.ts"));
    assert.ok(!paths.includes("ignored-by-parent.ts"));
    assert.ok(!paths.includes("ignored-by-parent-index.ts"));
    assert.ok(!paths.includes("ignored-by-kb.ts"));
    assert.ok(!paths.includes("ignored-by-kb-index.ts"));
  });
});
