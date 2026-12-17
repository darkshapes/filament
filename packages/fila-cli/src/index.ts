#!/usr/bin/env node
// `fila` binary — subcommand dispatch for the five semantic-core commands:
//   index, embed, query, judge, edge-detect
//
// Each command loads config via `loadFilaConfig`, wires semantic-core APIs,
// and prints structured output through the Logger.

import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";

import { KnowledgeIndexer } from "@darkshapes/semantic-core";
import type { KnowledgeConfig } from "@darkshapes/semantic-core";
import { getKnowledgeBasePath } from "@darkshapes/semantic-core";
import {
  HybridRetriever,
  type ScoredChunk,
  type RetrievalMode,
  VectorStore,
  createEmbeddingProvider,
} from "@darkshapes/semantic-core";
import { expertJudge, type JudgeOutput } from "@darkshapes/semantic-core";
import {
  detectSemanticEdges,
  type SemanticEdgeInput,
} from "@darkshapes/semantic-core";
import type { GraphifyOutput } from "@darkshapes/semantic-core";

import { Logger, defaultLogger } from "./logger.ts";
import { loadFilaConfig } from "./config.ts";
import {
  parseArgs,
  requiredString,
  optionalString,
  flag,
  commaList,
  type ArgMap,
} from "./args.ts";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

export interface FilaIndexTarget {
  name: string;
  path: string;
  language: string;
  respectIgnore?: boolean;
}

function detectLanguage(repoPath: string): string {
  if (existsSync(join(repoPath, "go.mod"))) return "go";
  if (existsSync(join(repoPath, "Cargo.toml"))) return "rust";
  if (
    existsSync(join(repoPath, "pom.xml")) ||
    existsSync(join(repoPath, "build.gradle"))
  )
    return "java";
  if (existsSync(join(repoPath, "composer.json"))) return "php";
  if (
    existsSync(join(repoPath, "pyproject.toml")) ||
    existsSync(join(repoPath, "setup.py"))
  )
    return "python";
  if (existsSync(join(repoPath, "package.json"))) {
    if (existsSync(join(repoPath, "tsconfig.json"))) return "typescript";
    return "javascript";
  }
  return "unknown";
}

function buildIndexTargets(
  repoPaths: string[],
  respectIgnore: boolean,
): FilaIndexTarget[] {
  return repoPaths.map((p) => ({
    name: p.split("/").pop() ?? p,
    path: p,
    language: detectLanguage(p),
    respectIgnore,
    isKnowledgeBase: undefined,
  }));
}

function printBuildKBResult(
  logger: Logger,
  result: Awaited<ReturnType<KnowledgeIndexer["buildKB"]>>,
): void {
  logger.info(`Build KB complete for project "${result.project}"`);
  logger.info(
    `  repos: ${result.repos.map((r) => `${r.name} (${r.chunkCount} chunks, ${r.language})`).join(", ") || "none"}`,
  );
  logger.info(`  total chunks: ${result.totalChunks}`);
  logger.info(`  total tokens: ${result.totalTokens}`);
  logger.info(`  cross-repo edges: ${result.crossRepoEdges}`);
  logger.info(`  duration: ${result.durationMs}ms`);
  logger.info(`  chunks path: ${result.chunksPath}`);
  if (result.unchanged)
    logger.info("  all repos up to date — nothing to build.");
}

function printIndexStats(
  logger: Logger,
  stats: Awaited<ReturnType<KnowledgeIndexer["embedChunks"]>>,
): void {
  logger.info(`Embed complete for project "${stats.project}"`);
  logger.info(`  provider: ${stats.embeddingProvider}`);
  logger.info(`  dimensions: ${stats.embeddingDimensions}`);
  logger.info(`  total chunks: ${stats.totalChunks}`);
  logger.info(`  total tokens: ${stats.totalTokens}`);
  logger.info(`  cross-repo edges: ${stats.crossRepoEdges}`);
  logger.info(`  duration: ${stats.indexDurationMs}ms`);
  for (const repo of stats.repos) {
    logger.info(`  repo ${repo.name}: ${repo.chunkCount} chunks`);
  }
}

// ---------------------------------------------------------------------------
// Command: index
// ---------------------------------------------------------------------------

async function cmdIndex(args: ArgMap, logger: Logger): Promise<void> {
  const project = requiredString(args, "project");
  const reposRaw = requiredString(args, "repos");
  const force = flag(args, "force");
  const quiet = flag(args, "quiet");
  const progress = flag(args, "progress");

  if (quiet) logger.setQuiet(true);
  if (progress) logger.setLevel("info");

  const repoPaths = commaList(reposRaw);
  if (repoPaths.length === 0) {
    throw new Error("--repos must contain at least one repo path");
  }

  const config = loadFilaConfig(project);
  const repos = buildIndexTargets(repoPaths, true);

  const indexer = new KnowledgeIndexer();
  const result = await indexer.buildKB(project, repos, config, {
    force,
    onProgress: (msg) => logger.progress(msg),
    onDetailedProgress: (p) => {
      if (logger.isQuiet()) return;
      logger.progress(
        `[${p.phase}] ${p.message} (${p.percent}%)${p.etaSeconds >= 0 ? ` ETA ~${p.etaSeconds}s` : ""}`,
      );
    },
  });

  printBuildKBResult(logger, result);
}

// ---------------------------------------------------------------------------
// Command: embed
// ---------------------------------------------------------------------------

async function cmdEmbed(args: ArgMap, logger: Logger): Promise<void> {
  const project = requiredString(args, "project");
  const providerOverride = optionalString(args, "provider");
  const quiet = flag(args, "quiet");
  const progress = flag(args, "progress");

  if (quiet) logger.setQuiet(true);
  if (progress) logger.setLevel("info");

  const config = loadFilaConfig(project);
  if (providerOverride) {
    config.embedding.provider =
      providerOverride as unknown as KnowledgeConfig["embedding"]["provider"];
  }

  const indexer = new KnowledgeIndexer();
  const stats = await indexer.embedChunks(project, config, {
    onProgress: (msg) => logger.progress(msg),
    onDetailedProgress: (p) => {
      if (logger.isQuiet()) return;
      logger.progress(
        `[${p.phase}] ${p.message} (${p.percent}%)${p.etaSeconds >= 0 ? ` ETA ~${p.etaSeconds}s` : ""}`,
      );
    },
  });

  printIndexStats(logger, stats);
}

// ---------------------------------------------------------------------------
// Command: query
// ---------------------------------------------------------------------------

async function cmdQuery(args: ArgMap, logger: Logger): Promise<void> {
  const project = requiredString(args, "project");
  const query = requiredString(args, "query");
  const reposFilter = optionalString(args, "repos");
  const mode = (optionalString(args, "mode") ??
    "vector+bm25+graph") as RetrievalMode;
  const rerankerName = optionalString(args, "reranker");
  const maxChunks = optionalString(args, "max-chunks")
    ? parseInt(optionalString(args, "max-chunks")!, 10)
    : undefined;
  const maxTokens = optionalString(args, "max-tokens")
    ? parseInt(optionalString(args, "max-tokens")!, 10)
    : undefined;
  const graphContext = flag(args, "graph-context");
  const output = optionalString(args, "output") ?? "text";
  const quiet = flag(args, "quiet");
  const debug = flag(args, "debug");

  if (quiet) logger.setQuiet(true);
  if (debug) logger.setLevel("debug");

  const config = loadFilaConfig(project);
  logger.debug(`Loaded config for project "${project}"`);
  logger.debug(
    `  mode=${mode} reranker=${rerankerName ?? config.retrieval.reranker}`,
  );

  const basePath = getKnowledgeBasePath(project);
  const dbPath = join(basePath, "lancedb");
  if (!existsSync(dbPath)) {
    throw new Error(
      `No vector store found at ${dbPath} — run "fila index" and "fila embed" first`,
    );
  }

  const vectorStore = new VectorStore(dbPath);
  await vectorStore.init({ ensureFts: false });

  const embedder = createEmbeddingProvider(config.embedding);
  logger.debug(
    `Embedding provider: ${embedder.name} (${embedder.dimensions} dims)`,
  );

  let graph = null;
  const graphPath = join(basePath, "system_graph_v2.json");
  if (existsSync(graphPath)) {
    try {
      const { ProjectGraphBuilder } = await import("@darkshapes/semantic-core");
      const graphData = JSON.parse(readFileSync(graphPath, "utf-8"));
      const gb = new ProjectGraphBuilder();
      await gb.importJson(graphData);
      graph = gb;
      logger.debug(`Loaded project graph from ${graphPath}`);
    } catch (err) {
      logger.debug(`Could not load project graph: ${err}`);
    }
  }

  let reranker = null;
  const rr = rerankerName ?? config.retrieval.reranker;
  if (rr && rr !== "none" && rr !== "auto") {
    try {
      const { createReranker } = await import("@darkshapes/semantic-core");
      reranker = createReranker(rr);
      logger.debug(`Reranker: ${rr}`);
    } catch (err) {
      logger.debug(`Could not create reranker "${rr}": ${err}`);
    }
  }

  const retriever = new HybridRetriever(
    vectorStore,
    embedder,
    graph,
    {
      maxChunks: maxChunks ?? config.retrieval.maxChunks,
      maxTokens: maxTokens ?? config.retrieval.maxTokens,
      hybridWeights: config.retrieval.hybridWeights,
    },
    reranker,
  );

  const filterRepos = reposFilter ? commaList(reposFilter) : undefined;
  const result = await retriever.retrieve(query, {
    repoFilter: filterRepos,
    maxChunks,
    maxTokens,
    mode,
  });

  if (output === "json") {
    console.log(JSON.stringify(result, null, 2));
    return;
  }

  // text output
  console.log(`\nQuery: ${query}`);
  console.log(
    `Mode: ${mode} | total chunks: ${result.chunks.length} | total tokens: ${result.totalTokens}\n`,
  );

  for (const [i, chunk] of result.chunks.entries()) {
    console.log(
      `--- ${i + 1}. [${chunk.source}] score=${chunk.score.toFixed(3)} ---`,
    );
    console.log(
      `  ${chunk.chunk.repoName}:${chunk.chunk.filePath}:${chunk.chunk.startLine}-${chunk.chunk.endLine}`,
    );
    if (chunk.chunk.entityName)
      console.log(
        `  entity: ${chunk.chunk.entityName} (${chunk.chunk.entityType})`,
      );
    if (chunk.explanation) console.log(`  ${chunk.explanation}`);
    const preview = chunk.chunk.content.slice(0, 200).replace(/\n/g, " ");
    console.log(`  ${preview}${chunk.chunk.content.length > 200 ? "…" : ""}`);
    console.log("");
  }

  if (graphContext && result.graphContext) {
    console.log("=== Graph context ===");
    console.log(result.graphContext);
    console.log("");
  }
}

// ---------------------------------------------------------------------------
// Command: judge
// ---------------------------------------------------------------------------

async function cmdJudge(args: ArgMap, logger: Logger): Promise<void> {
  const project = requiredString(args, "project");
  const query = requiredString(args, "query");
  const answersPath = requiredString(args, "answers");
  const judgeOutputPath = requiredString(args, "judge-output");
  const expertChunksPath = optionalString(args, "expert-chunks");
  const output = optionalString(args, "output") ?? "text";
  const quiet = flag(args, "quiet");

  if (quiet) logger.setQuiet(true);

  // Parse answers
  let answers: Record<string, string>;
  try {
    answers = JSON.parse(readFileSync(answersPath, "utf-8"));
  } catch (err) {
    throw new Error(`Failed to read --answers file "${answersPath}": ${err}`);
  }
  if (!answers || typeof answers !== "object" || Array.isArray(answers)) {
    throw new Error(
      `--answers must be a JSON object {"mode": "answer text", ...}`,
    );
  }

  // Parse and validate judge output
  let judgeOutput: JudgeOutput;
  try {
    judgeOutput = JSON.parse(readFileSync(judgeOutputPath, "utf-8"));
  } catch (err) {
    throw new Error(
      `Failed to read --judge-output file "${judgeOutputPath}": ${err}`,
    );
  }
  if (
    !judgeOutput ||
    typeof judgeOutput !== "object" ||
    Array.isArray(judgeOutput)
  ) {
    throw new Error(
      `--judge-output must be a JSON object per the JudgeOutput shape`,
    );
  }
  if (typeof judgeOutput.expert_answer !== "string") {
    throw new Error(`--judge-output is missing required "expert_answer" field`);
  }

  // Optional expert chunks
  let expertChunks: ScoredChunk[] = [];
  if (expertChunksPath) {
    try {
      expertChunks = JSON.parse(readFileSync(expertChunksPath, "utf-8"));
      if (!Array.isArray(expertChunks)) throw new Error("not an array");
    } catch (err) {
      throw new Error(
        `Failed to read --expert-chunks file "${expertChunksPath}": ${err}`,
      );
    }
  }

  const result = await expertJudge(query, answers, expertChunks, judgeOutput);

  if (output === "json") {
    console.log(JSON.stringify(result, null, 2));
    return;
  }

  console.log(`\nJudge results for query: ${query}\n`);
  console.log(`Expert answer:\n${result.expertAnswer ?? "(none provided)"}\n`);
  for (const [mode, score] of Object.entries(result.scores)) {
    console.log(`--- ${mode} ---`);
    console.log(`  correctness:   ${score.correctness}`);
    console.log(`  completeness:  ${score.completeness}`);
    console.log(`  groundedness:  ${score.groundedness}`);
    console.log(`  overall:       ${score.overall}`);
    if (score.hallucination_count !== undefined)
      console.log(`  hallucinations: ${score.hallucination_count}`);
    console.log(`  reasoning:     ${score.reasoning}`);
    console.log("");
  }
}

// ---------------------------------------------------------------------------
// Command: edge-detect
// ---------------------------------------------------------------------------

async function cmdEdgeDetect(args: ArgMap, logger: Logger): Promise<void> {
  const project = requiredString(args, "project");
  const repoPath = requiredString(args, "repo-path");
  const graphPath = requiredString(args, "graph");
  const preformattedPath = requiredString(args, "preformatted");
  const output = optionalString(args, "output") ?? "text";
  const quiet = flag(args, "quiet");

  if (quiet) logger.setQuiet(true);

  // Load graph
  let graph: GraphifyOutput;
  try {
    graph = JSON.parse(readFileSync(graphPath, "utf-8"));
  } catch (err) {
    throw new Error(`Failed to read --graph file "${graphPath}": ${err}`);
  }
  if (!graph || !Array.isArray(graph.nodes) || !Array.isArray(graph.links)) {
    throw new Error(
      `--graph must be a GraphifyOutput with "nodes" and "links" arrays`,
    );
  }

  // Load preformatted edge input
  let raw: SemanticEdgeInput;
  try {
    raw = JSON.parse(readFileSync(preformattedPath, "utf-8"));
  } catch (err) {
    throw new Error(
      `Failed to read --preformatted file "${preformattedPath}": ${err}`,
    );
  }
  if (
    !raw ||
    typeof raw.entityList !== "string" ||
    typeof raw.edgesOutput !== "string"
  ) {
    throw new Error(
      `--preformatted must be a SemanticEdgeInput with "entityList" and "edgesOutput" strings`,
    );
  }

  const edgeInput: SemanticEdgeInput = {
    entityList: raw.entityList,
    edgesOutput: raw.edgesOutput,
  };

  const result = await detectSemanticEdges(repoPath, graph, edgeInput);

  if (output === "json") {
    console.log(JSON.stringify(result, null, 2));
    return;
  }

  console.log(`\nSemantic edge detection for repo: ${repoPath}\n`);
  console.log(`Files analyzed: ${result.filesAnalyzed}`);
  console.log(`Tokens used: ${result.tokensUsed}`);
  console.log(`Detected edges: ${result.edges.length}\n`);

  for (const edge of result.edges) {
    console.log(
      `  ${edge.source} -> ${edge.target} [${edge.type}] confidence=${edge.confidence}`,
    );
    if (edge.evidence) console.log(`    evidence: ${edge.evidence}`);
  }
  console.log("");
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

interface CommandMeta {
  usage: string;
  description: string;
}

const COMMANDS: Record<string, CommandMeta> = {
  index: {
    usage:
      "fila index --project <name> --repos <path>[,<path>...] [--force] [--progress|--quiet] [--debug]",
    description:
      "Build a knowledge base (chunks + AST graphs + cross-repo edges) without embedding",
  },
  embed: {
    usage:
      "fila embed --project <name> [--provider <provider>] [--progress|--quiet] [--debug]",
    description:
      "Embed new/changed chunks into LanceDB and rebuild the FTS index",
  },
  query: {
    usage:
      "fila query --project <name> --query <text> [--repos <name>[,...]] [--mode <mode>] [--reranker <reranker>] [--max-chunks <n>] [--max-tokens <n>] [--graph-context] [--output <json|text>] [--debug]",
    description:
      "Retrieve ranked, reranked chunks for a natural-language or identifier query",
  },
  judge: {
    usage:
      "fila judge --project <name> --query <text> --answers <json-file> --judge-output <json-file> [--expert-chunks <json-file>] [--output <json|text>] [--debug]",
    description:
      "Score candidate answers against preformatted judge output (no LLM call)",
  },
  "edge-detect": {
    usage:
      "fila edge-detect --project <name> --repo-path <path> --graph <json-file> --preformatted <json-file> [--output <json|text>] [--debug]",
    description:
      "Detect semantic edges from preformatted graph/entity input (no LLM call)",
  },
};

function printHelp(): void {
  console.log("fila — Semantic code search CLI\n");
  console.log("Usage: fila <command> [options]\n");
  console.log("Commands:");
  for (const [name, meta] of Object.entries(COMMANDS)) {
    console.log(`  ${name.padEnd(14)} ${meta.description}`);
  }
  console.log("\nRun `fila <command> --help` for per-command options.");
  console.log("\nGlobal options:");
  console.log("  --debug     Enable debug logging");
  console.log("  --quiet     Suppress non-error output");
}

async function main(argv: string[]): Promise<void> {
  const { args, positionals } = parseArgs(argv);

  if (positionals.length === 0) {
    printHelp();
    process.exit(positionals.length === 0 ? 0 : 0);
  }

  const command = positionals[0];

  if (command === "--help" || command === "-h") {
    printHelp();
    process.exit(0);
  }

  // Per-command --help
  if (flag(args, "help") || command === "--help" || command === "-h") {
    const meta = COMMANDS[command];
    if (!meta) {
      console.error(`Unknown command: ${command}`);
      process.exit(1);
    }
    console.log(`\n${meta.description}\n`);
    console.log(`Usage: ${meta.usage}\n`);
    process.exit(0);
  }

  if (!(command in COMMANDS)) {
    console.error(`Unknown command: ${command}`);
    console.log("Run `fila --help` for available commands.");
    process.exit(1);
  }

  const logger = defaultLogger;
  if (flag(args, "debug")) logger.setLevel("debug");

  try {
    switch (command) {
      case "index":
        await cmdIndex(args, logger);
        break;
      case "embed":
        await cmdEmbed(args, logger);
        break;
      case "query":
        await cmdQuery(args, logger);
        break;
      case "judge":
        await cmdJudge(args, logger);
        break;
      case "edge-detect":
        await cmdEdgeDetect(args, logger);
        break;
      default:
        throw new Error(`Unknown command: ${command}`);
    }
  } catch (err) {
    logger.error(err instanceof Error ? err.message : String(err));
    process.exit(1);
  }
}

main(process.argv.slice(2));
