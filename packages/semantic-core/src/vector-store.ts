import type { CodeChunk, ScoredChunk } from "./types.ts";

export interface ReplaceFileChunksSummary {
  filesDeleted: number;
  rowsAdded: number;
  rowsBackedUp: number;
  rowsRestored: number;
}

export interface DeleteFileChunksExceptSummary {
  filesChecked: number;
  rowsScanned: number;
  rowsDeleted: number;
}

export class VectorStore {
  private db: any; // lancedb.Connection
  private table: any; // lancedb.Table
  private dbPath: string;
  private initialized: boolean = false;

  constructor(dbPath: string) {
    this.dbPath = dbPath;
  }

  /** Initialize connection, create or open table */
  async init(opts: { ensureFts?: boolean } = {}): Promise<void> {
    let lancedb: typeof import("@lancedb/lancedb");
    try {
      lancedb = await import("@lancedb/lancedb");
    } catch {
      throw new Error(
        "@lancedb/lancedb is not installed. Install it with: npm install @lancedb/lancedb",
      );
    }
    this.db = await lancedb.connect(this.dbPath);
    try {
      this.table = await this.db.openTable("chunks");
      if (opts.ensureFts === true) await this.ensureFtsIndex();
      this.initialized = true;
    } catch {
      // Table doesn't exist yet — will be created on first upsert
      this.initialized = true;
    }
  }

  /** Create or rebuild the full-text search index on contextualizedContent */
  private async ensureFtsIndex(): Promise<void> {
    if (!this.table) return;
    try {
      const lancedb = await import("@lancedb/lancedb");
      await this.table.createIndex("contextualizedContent", {
        config: lancedb.Index.fts(),
        replace: true,
      });
    } catch {
      // Index creation can fail on empty tables or unsupported configs — non-fatal
    }
  }

  /** Insert or replace chunks with embeddings */
  async upsertChunks(
    chunks: Array<CodeChunk & { embedding: number[] }>,
  ): Promise<void> {
    // Map chunks to flat row objects for LanceDB
    const rows = chunks.map((c) => ({
      id: c.id,
      vector: c.embedding, // LanceDB uses 'vector' field for embeddings
      content: c.content,
      embedText: c.embedText ?? c.contextualizedContent,
      contextualizedContent: c.contextualizedContent,
      contextPrefix: c.contextPrefix,
      filePath: c.filePath,
      repoName: c.repoName,
      project: c.project,
      entityType: c.entityType,
      entityName: c.entityName ?? "",
      parentEntity: c.parentEntity ?? "",
      language: c.language,
      startLine: c.startLine,
      endLine: c.endLine,
      tokens: c.tokens,
      stableKey: c.stableKey ?? "",
      contentHash: c.contentHash ?? "",
      embedHash: c.embedHash ?? "",
      dirty: c.dirty ?? false,
      isKnowledgeBase: c.isKnowledgeBase === true,
    }));

    if (!this.table) {
      this.table = await this.db.createTable("chunks", rows, {
        mode: "overwrite",
      });
    } else {
      // Delete existing chunks for the same project, then add new ones
      // This handles re-indexing
      const project = chunks[0]?.project;
      if (project) {
        try {
          await this.table.delete(`project = '${project.replace(/'/g, "''")}'`);
        } catch {
          /* ok if empty */
        }
      }
      await this.table.add(rows);
    }
    // Rebuild FTS index after data changes
    await this.ensureFtsIndex();
  }

  /** Semantic vector search */
  async vectorSearch(
    queryEmbedding: number[],
    opts?: {
      limit?: number;
      filter?: string;
    },
  ): Promise<ScoredChunk[]> {
    if (!this.table) return [];
    let query = this.table.search(queryEmbedding).limit(opts?.limit ?? 20);
    if (opts?.filter) query = query.where(opts.filter);
    const results = await query.toArray();
    return results.map((r: any) => ({
      chunk: rowToChunk(r),
      score: r._distance != null ? 1 / (1 + r._distance) : 0.5,
      source: "vector" as const,
    }));
  }

  /** Full-text BM25 search (LanceDB built-in FTS) */
  async fullTextSearch(
    queryText: string,
    limit: number = 20,
    filter?: string,
  ): Promise<ScoredChunk[]> {
    if (!this.table) return [];
    try {
      let query = this.table
        .search(queryText, "fts", "contextualizedContent")
        .limit(limit);
      if (filter) query = query.where(filter);
      const results = await query.toArray();
      return results.map((r: any, index: number) => {
        const score = lexicalScore(queryText, r, index, results.length);
        return {
          chunk: rowToChunk(r),
          score,
          source: "bm25" as const,
          lexicalScore: score,
        };
      });
    } catch {
      // FTS index may not exist
      return [];
    }
  }

  /** Get specific chunks by their IDs */
  async getByIds(ids: string[]): Promise<CodeChunk[]> {
    if (!this.table || ids.length === 0) return [];
    const filter = ids.map((id) => `id = '${id}'`).join(" OR ");
    try {
      const results = await this.table.filter(filter).toArray();
      return results.map((r: any) => rowToChunk(r));
    } catch {
      return [];
    }
  }

  /** Look up chunks by repo + file + entity name — for direct AST graph expansion.
   *  Returns ScoredChunks with a fixed graph-expansion score. */
  async getChunksByEntity(
    lookups: Array<{ repoName: string; filePath: string; entityName?: string }>,
  ): Promise<ScoredChunk[]> {
    if (!this.table || lookups.length === 0) return [];
    const esc = escapeSqlString;
    const conditions = lookups.map((l) => {
      const base = `repoName = '${esc(l.repoName)}' AND filePath = '${esc(l.filePath)}'`;
      return l.entityName
        ? `(${base} AND entityName = '${esc(l.entityName)}')`
        : `(${base})`;
    });
    try {
      // Query in batches to avoid overly long filters
      const allResults: ScoredChunk[] = [];
      const batchSize = 20;
      for (let i = 0; i < conditions.length; i += batchSize) {
        const batch = conditions.slice(i, i + batchSize).join(" OR ");
        const results = await this.table
          .filter(batch)
          .limit(batchSize * 2)
          .toArray();
        for (const r of results) {
          allResults.push({
            chunk: rowToChunk(r),
            score: 0.75,
            source: "graph" as const,
            graphScore: 0.75,
            explanation: "Graph expansion from related AST node",
          });
        }
      }
      return allResults;
    } catch {
      return [];
    }
  }

  /** Get all chunks for a specific file in a repo (for incremental comparison) */
  async getChunksByFile(
    repoName: string,
    filePath: string,
  ): Promise<Array<CodeChunk & { embedding?: number[] }>> {
    if (!this.table) return [];
    const esc = escapeSqlString;
    try {
      const results = await this.table
        .filter(
          `repoName = '${esc(repoName)}' AND filePath = '${esc(filePath)}'`,
        )
        .toArray();
      if (results.length > 0) {
        return results.map((r: any) => ({
          ...rowToChunk(r),
          embedding: rowVectorToArray(r.vector),
        }));
      }
    } catch {
      // LanceDB SQL string filters can reject Windows paths containing backslashes.
    }

    try {
      const normalizedTarget = normalizeStoredPath(filePath);
      const repoResults = await this.table.query().toArray();
      return repoResults
        .filter(
          (r: any) =>
            r.repoName === repoName &&
            normalizeStoredPath(r.filePath ?? "") === normalizedTarget,
        )
        .map((r: any) => ({
          ...rowToChunk(r),
          embedding: rowVectorToArray(r.vector),
        }));
    } catch {
      return [];
    }
  }

  async rebuildFtsIndex(): Promise<void> {
    await this.ensureFtsIndex();
  }

  /** Delete specific chunks by their IDs (for surgical updates) */
  async deleteChunksByIds(ids: string[]): Promise<void> {
    if (!this.table || ids.length === 0) return;
    // Batch deletes to avoid overly long filter strings
    const batchSize = 50;
    for (let i = 0; i < ids.length; i += batchSize) {
      const batch = ids.slice(i, i + batchSize);
      const filter = batch
        .map((id) => `id = '${id.replace(/'/g, "''")}'`)
        .join(" OR ");
      try {
        await this.table.delete(filter);
      } catch {
        /* ok if chunk doesn't exist */
      }
    }
  }

  /** Delete stale rows for affected files while preserving current chunk IDs. */
  async deleteFileChunksExcept(
    project: string,
    files: Array<{ repoName: string; filePath: string }>,
    keepIds: Set<string>,
    opts: { rebuildFts?: boolean } = {},
  ): Promise<DeleteFileChunksExceptSummary> {
    if (!this.table || files.length === 0)
      return { filesChecked: 0, rowsScanned: 0, rowsDeleted: 0 };

    const byRepo = groupFilesByRepo(files);
    const staleIds = new Set<string>();
    let rowsScanned = 0;

    for (const [repoName, filePaths] of byRepo) {
      const targetFiles = new Set(filePaths.map(normalizeStoredPath));
      let rows: Array<{
        id?: string;
        filePath?: string;
        repoName?: string;
        project?: string;
      }>;
      try {
        rows = await this.table
          .query()
          .where(
            `project = '${escapeSqlString(project)}' AND repoName = '${escapeSqlString(repoName)}'`,
          )
          .select(["id", "filePath", "repoName", "project"])
          .toArray();
      } catch {
        rows = await this.table.query().toArray();
      }

      for (const row of rows) {
        if (row.project !== project || row.repoName !== repoName) continue;
        if (!targetFiles.has(normalizeStoredPath(row.filePath ?? ""))) continue;
        rowsScanned++;
        if (row.id && !keepIds.has(row.id)) staleIds.add(row.id);
      }
    }

    await this.deleteChunksByIds([...staleIds]);
    if (staleIds.size > 0 && opts.rebuildFts !== false)
      await this.ensureFtsIndex();
    return {
      filesChecked: files.length,
      rowsScanned,
      rowsDeleted: staleIds.size,
    };
  }

  /** Get all chunk IDs for a project (for incremental diff) */
  async getChunkIds(project: string): Promise<string[]> {
    if (!this.table) return [];
    try {
      const escapedProject = escapeSqlString(project);
      const results = await this.table
        .query()
        .where(`project = '${escapedProject}'`)
        .select(["id"])
        .toArray();
      return results.map((r: any) => r.id as string);
    } catch {
      return [];
    }
  }

  /** Get index statistics */
  async getStats(): Promise<{ rowCount: number } | null> {
    if (!this.table) return null;
    try {
      const count = await this.table.countRows();
      return { rowCount: count };
    } catch {
      return null;
    }
  }

  /** Check if the store has data */
  async hasData(): Promise<boolean> {
    const stats = await this.getStats();
    return (stats?.rowCount ?? 0) > 0;
  }

  /** Delete chunks for specific files within a repo (for incremental re-indexing) */
  async deleteFileChunks(
    project: string,
    repoName: string,
    filePaths: string[],
  ): Promise<void> {
    if (!this.table || filePaths.length === 0) return;
    const ids: string[] = [];
    for (const filePath of filePaths) {
      for (const chunk of await this.getChunksByFile(repoName, filePath)) {
        ids.push(chunk.id);
      }
    }
    if (ids.length > 0) {
      await this.deleteChunksByIds(ids);
      return;
    }
    const escapedProject = escapeSqlString(project);
    const escapedRepo = escapeSqlString(repoName);
    const fileFilter = filePaths
      .map((f) => `'${escapeSqlString(f)}'`)
      .join(", ");
    try {
      await this.table.delete(
        `project = '${escapedProject}' AND repoName = '${escapedRepo}' AND filePath IN (${fileFilter})`,
      );
    } catch {
      /* ok if empty */
    }
  }

  /** Add chunks without deleting existing project data (for incremental updates) */
  async addChunks(
    chunks: Array<CodeChunk & { embedding: number[] }>,
    opts: { rebuildFts?: boolean } = {},
  ): Promise<void> {
    if (chunks.length === 0) return;
    const rows = chunks.map((c) => ({
      id: c.id,
      vector: c.embedding,
      content: c.content,
      embedText: c.embedText ?? c.contextualizedContent,
      contextualizedContent: c.contextualizedContent,
      contextPrefix: c.contextPrefix,
      filePath: c.filePath,
      repoName: c.repoName,
      project: c.project,
      entityType: c.entityType,
      entityName: c.entityName ?? "",
      parentEntity: c.parentEntity ?? "",
      language: c.language,
      startLine: c.startLine,
      endLine: c.endLine,
      tokens: c.tokens,
      stableKey: c.stableKey ?? "",
      contentHash: c.contentHash ?? "",
      embedHash: c.embedHash ?? "",
      dirty: c.dirty ?? false,
      isKnowledgeBase: c.isKnowledgeBase === true,
    }));

    if (!this.table) {
      this.table = await this.db.createTable("chunks", rows, {
        mode: "overwrite",
      });
    } else {
      await this.table.add(rows);
    }
    if (opts.rebuildFts !== false) await this.ensureFtsIndex();
  }

  /** Replace file rows with rollback if add fails after deletion. */
  async replaceFileChunks(
    project: string,
    filesToDelete: Array<{ repoName: string; filePath: string }>,
    chunksToAdd: Array<CodeChunk & { embedding: number[] }>,
  ): Promise<ReplaceFileChunksSummary> {
    if (filesToDelete.length === 0) {
      await this.addChunks(chunksToAdd);
      return {
        filesDeleted: 0,
        rowsAdded: chunksToAdd.length,
        rowsBackedUp: 0,
        rowsRestored: 0,
      };
    }

    const backups: Array<CodeChunk & { embedding: number[] }> = [];
    const byRepo = groupFilesByRepo(filesToDelete);
    for (const [repoName, filePaths] of byRepo) {
      for (const filePath of filePaths) {
        for (const chunk of await this.getChunksByFile(repoName, filePath)) {
          if (Array.isArray(chunk.embedding))
            backups.push(chunk as CodeChunk & { embedding: number[] });
        }
      }
    }

    let restored = 0;
    try {
      for (const [repoName, filePaths] of byRepo) {
        await this.deleteFileChunks(project, repoName, filePaths);
      }
      if (chunksToAdd.length > 0) {
        await this.addChunks(chunksToAdd);
      } else {
        await this.ensureFtsIndex();
      }
      return {
        filesDeleted: filesToDelete.length,
        rowsAdded: chunksToAdd.length,
        rowsBackedUp: backups.length,
        rowsRestored: 0,
      };
    } catch (err) {
      if (backups.length > 0) {
        try {
          await this.addChunks(
            backups.map((chunk) => ({ ...chunk, dirty: true })),
          );
          restored = backups.length;
        } catch {
          // Preserve the original failure; rollback failure is best-effort.
        }
      }
      const message = err instanceof Error ? err.message : String(err);
      throw new Error(
        `replaceFileChunks failed; backedUp=${backups.length}, restored=${restored}, rowsToAdd=${chunksToAdd.length}: ${message}`,
      );
    }
  }

  /** Mark chunks from changed files as possibly stale while debounce/re-embedding is pending. */
  async markFilesDirty(
    project: string,
    files: Array<{ repoName: string; filePath: string }>,
    dirty: boolean = true,
  ): Promise<number> {
    if (!this.table || files.length === 0) return 0;
    const byRepo = new Map<string, string[]>();
    for (const file of files) {
      const list = byRepo.get(file.repoName) ?? [];
      list.push(file.filePath);
      byRepo.set(file.repoName, list);
    }

    let marked = 0;
    for (const [repoName, filePaths] of byRepo) {
      const existing = new Map<string, CodeChunk & { embedding?: number[] }>();
      for (const filePath of filePaths) {
        for (const chunk of await this.getChunksByFile(repoName, filePath)) {
          existing.set(chunk.id, { ...chunk, dirty });
        }
      }
      if (existing.size === 0) continue;
      await this.deleteFileChunks(project, repoName, filePaths);
      await this.addChunks(
        [...existing.values()].filter(
          (chunk): chunk is CodeChunk & { embedding: number[] } =>
            Array.isArray(chunk.embedding),
        ),
      );
      marked += existing.size;
    }
    return marked;
  }

  /** Indexed structural search over stored chunk metadata and content. */
  async astSearch(
    queryText: string,
    limit: number = 20,
    filter?: string,
  ): Promise<ScoredChunk[]> {
    if (!this.table) return [];
    try {
      const scanLimit = Number.parseInt(
        process.env.CODE_SEARCH_AST_SCAN_LIMIT ?? "",
        10,
      );
      let query = this.table
        .query()
        .limit(
          Number.isFinite(scanLimit) && scanLimit > 0
            ? scanLimit
            : Math.max(limit * 200, 50_000),
        );
      if (filter) query = query.where(filter);
      const rows = await query.toArray();
      return rows
        .map((row: any) => {
          const scored = astScore(queryText, row);
          return {
            chunk: rowToChunk(row),
            score: scored.score,
            source: "ast" as const,
            astScore: scored.score,
            explanation: scored.explanation,
            matchedSignals: scored.signals,
          };
        })
        .filter((result: ScoredChunk) => result.score > 0)
        .sort(
          (a: ScoredChunk, b: ScoredChunk) =>
            b.score - a.score ||
            a.chunk.filePath.localeCompare(b.chunk.filePath) ||
            a.chunk.startLine - b.chunk.startLine,
        )
        .slice(0, limit);
    } catch {
      return [];
    }
  }
}

function groupFilesByRepo(
  files: Array<{ repoName: string; filePath: string }>,
): Map<string, string[]> {
  const byRepo = new Map<string, string[]>();
  for (const file of files) {
    const list = byRepo.get(file.repoName) ?? [];
    if (!list.includes(file.filePath)) list.push(file.filePath);
    byRepo.set(file.repoName, list);
  }
  return byRepo;
}

function escapeSqlString(value: string): string {
  return value.replace(/\\/g, "\\\\").replace(/'/g, "''");
}

function normalizeStoredPath(value: string): string {
  return value.replace(/\\/g, "/");
}

function lexicalScore(
  queryText: string,
  row: any,
  rank: number,
  resultCount: number,
): number {
  const native =
    typeof row._relevance_score === "number" &&
    Number.isFinite(row._relevance_score)
      ? Math.max(0, row._relevance_score)
      : 0;
  const text = [
    row.filePath,
    row.entityName,
    row.parentEntity,
    row.content,
    row.contextualizedContent,
  ]
    .filter(Boolean)
    .join("\n")
    .toLowerCase();
  const tokens = tokenizeSearchText(queryText);
  const unique = new Set(tokens);
  let exactHits = 0;
  let tokenHits = 0;
  for (const token of unique) {
    if (text.includes(token)) tokenHits += 1;
  }
  const exact = queryText.trim().toLowerCase();
  if (exact.length >= 2) exactHits = countOccurrences(text, exact);
  const coverage = unique.size > 0 ? tokenHits / unique.size : 0;
  const exactComponent = Math.min(1, exactHits / 3);
  const rankComponent =
    resultCount > 1 ? 1 - rank / Math.max(1, resultCount - 1) : 1;
  const derived = coverage * 0.5 + exactComponent * 0.4 + rankComponent * 0.1;
  return Math.max(native, derived);
}

function tokenizeSearchText(text: string): string[] {
  return text
    .toLowerCase()
    .split(/[^a-z0-9_$.-]+/)
    .flatMap((token) => token.split(/[._-]+/).concat(token))
    .filter((token) => token.length >= 2);
}

function countOccurrences(text: string, needle: string): number {
  let count = 0;
  let index = 0;
  while (needle && (index = text.indexOf(needle, index)) !== -1) {
    count += 1;
    index += needle.length;
  }
  return count;
}

function astScore(
  queryText: string,
  row: any,
): { score: number; explanation: string; signals: string[] } {
  const query = queryText.trim();
  if (!query) return { score: 0, explanation: "Empty AST query", signals: [] };
  const lower = query.toLowerCase();
  const content = String(row.content ?? "");
  const haystack = [
    row.filePath,
    row.entityType,
    row.entityName,
    row.parentEntity,
    row.contextPrefix,
    content,
  ]
    .filter(Boolean)
    .join("\n")
    .toLowerCase();
  const signals: string[] = [];
  let score = 0;

  const kind = requestedEntityKind(lower);
  if (kind && row.entityType === kind) {
    score += 0.3;
    signals.push(`kind:${kind}`);
  }

  const callTarget = lower.match(
    /\b(?:call(?:ing)?|invoke(?:s|d)?|use(?:s|d)?|using)\s+([a-zA-Z_$][\w$.-]*)/,
  )?.[1];
  if (
    callTarget &&
    new RegExp(`\\b${escapeRegExp(callTarget)}\\s*\\(`, "i").test(content)
  ) {
    score += 0.55;
    signals.push(`calls:${callTarget}`);
  }

  const importMatch = lower.match(
    /\bimports?\s+(?:from\s+)?['"`]?([^'"`\s]+)|\bfrom\s+['"`]([^'"`]+)['"`]/,
  );
  const importTarget =
    importMatch?.[1] ??
    importMatch?.[2] ??
    lower.match(/\bimports?\s+(?:of\s+)?(?:package\s+)?([@\w./-]+)/)?.[1];
  if (
    importTarget &&
    /\b(import|require)\b/.test(content) &&
    content.toLowerCase().includes(importTarget)
  ) {
    score += 0.55;
    signals.push(`imports:${importTarget}`);
  }

  const extendsTarget = lower.match(/\bextends\s+([a-zA-Z_$][\w$]*)/)?.[1];
  if (
    extendsTarget &&
    new RegExp(`\\bextends\\s+${escapeRegExp(extendsTarget)}\\b`, "i").test(
      content,
    )
  ) {
    score += 0.55;
    signals.push(`extends:${extendsTarget}`);
  }

  const patternRegex = astPatternRegex(query);
  const normalizedPattern = normalizePattern(query);
  if (
    (patternRegex && patternRegex.test(content)) ||
    (normalizedPattern.length >= 3 &&
      normalizePattern(content).includes(normalizedPattern))
  ) {
    score += 0.45;
    signals.push("pattern");
  }

  const tokens = tokenizeSearchText(query).filter(
    (token) => !AST_STOP_WORDS.has(token),
  );
  if (tokens.length > 0) {
    const hits = tokens.filter((token) => haystack.includes(token));
    if (hits.length > 0) {
      score += Math.min(0.35, (hits.length / tokens.length) * 0.35);
      signals.push(...hits.slice(0, 5).map((token) => `token:${token}`));
    }
  }

  const capped = Math.min(1, score);
  return {
    score: capped,
    explanation:
      signals.length > 0
        ? `AST structural match: ${signals.join(", ")}`
        : "No structural match",
    signals,
  };
}

const AST_STOP_WORDS = new Set([
  "find",
  "show",
  "where",
  "that",
  "with",
  "have",
  "has",
  "the",
  "and",
  "for",
  "all",
  "code",
]);

function requestedEntityKind(query: string): CodeChunk["entityType"] | null {
  if (/\b(function|functions|fn|async function)\b/.test(query))
    return "function";
  if (/\b(method|methods)\b/.test(query)) return "method";
  if (/\b(class|classes)\b/.test(query)) return "class";
  if (/\b(interface|interfaces)\b/.test(query)) return "interface";
  if (/\b(type|types|enum|trait)\b/.test(query)) return "type";
  if (/\b(import|imports)\b/.test(query)) return "import";
  return null;
}

function normalizePattern(value: string): string {
  return value
    .replace(/\$\$\$/g, "")
    .replace(/\$[A-Za-z_][\w$]*/g, "")
    .replace(/\s+/g, "")
    .toLowerCase();
}

function astPatternRegex(value: string): RegExp | null {
  if (!/[(){};$]/.test(value)) return null;
  const input = value.trim();
  let pattern = "";
  for (let index = 0; index < input.length; ) {
    if (input.startsWith("$$$", index)) {
      pattern += "[\\s\\S]*?";
      index += 3;
      continue;
    }
    const rest = input.slice(index);
    const variable = rest.match(/^\$[A-Za-z_][\w$]*/);
    if (variable) {
      pattern += "[A-Za-z_$][\\w$]*";
      index += variable[0].length;
      continue;
    }
    const whitespace = rest.match(/^\s+/);
    if (whitespace) {
      pattern += "\\s+";
      index += whitespace[0].length;
      continue;
    }
    pattern += escapeRegExp(input[index]);
    index += 1;
  }
  try {
    return new RegExp(pattern, "i");
  } catch {
    return null;
  }
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function rowVectorToArray(vector: unknown): number[] | undefined {
  if (Array.isArray(vector)) return vector;
  if (
    vector &&
    typeof (vector as { toArray?: unknown }).toArray === "function"
  ) {
    return Array.from(
      (vector as { toArray: () => Iterable<number> }).toArray(),
    );
  }
  if (
    vector &&
    typeof (vector as { length?: unknown; get?: unknown }).length ===
      "number" &&
    typeof (vector as { get?: unknown }).get === "function"
  ) {
    const typed = vector as { length: number; get: (index: number) => number };
    return Array.from({ length: typed.length }, (_, index) => typed.get(index));
  }
  return undefined;
}

function rowToChunk(row: any): CodeChunk {
  return {
    id: row.id,
    filePath: row.filePath,
    repoName: row.repoName,
    project: row.project,
    startLine: row.startLine,
    endLine: row.endLine,
    content: row.content,
    embedText: row.embedText || undefined,
    contextPrefix: row.contextPrefix,
    contextualizedContent: row.contextualizedContent,
    language: row.language,
    entityType: row.entityType,
    entityName: row.entityName || undefined,
    parentEntity: row.parentEntity || undefined,
    tokens: row.tokens,
    stableKey: row.stableKey || undefined,
    contentHash: row.contentHash || undefined,
    embedHash: row.embedHash || undefined,
    dirty: row.dirty === true,
    isKnowledgeBase: row.isKnowledgeBase === true,
    imports: [],
    exports: [],
  };
}
