/**
 * Semantic edge detection — parses preformatted edge output.
 *
 * Finds structural relationships invisible to AST analysis:
 * - Dependency injection bindings
 * - Event emitter/listener wiring
 * - Config-driven routing (decorators → handlers)
 * - Dynamic dispatch (factory/registry patterns)
 *
 * LLM-free: the caller (CLI package) is responsible for obtaining
 * preformatted edge input per the semantic-edge-detector skill and
 * passing it to this function. This module only parses and validates
 * the edges against the graph.
 */

import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { GraphifyEdge, GraphifyOutput } from "./types.ts";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface SemanticEdgeResult {
  edges: GraphifyEdge[];
  filesAnalyzed: number;
  tokensUsed: number;
}

/**
 * Preformatted edge input supplied by the caller (CLI package) per the
 * semantic-edge-detector skill. The caller fills in entityList and
 * fileContents from the skill template.
 */
export interface SemanticEdgeInput {
  /** Known entities from the AST graph, formatted as "id (type)" per line. */
  entityList: string;
  /** Preformatted edge output (JSON with an "edges" array) from the caller. */
  edgesOutput: string;
}

// ---------------------------------------------------------------------------
// Pattern detection for candidate files (deterministic, no LLM)
// ---------------------------------------------------------------------------

const DI_EVENT_PATTERNS = [
  // DI patterns
  /\@Injectable|\@Inject|\@Autowired/,
  /container\.(?:register|bind|singleton|resolve)/,
  /\$this->app->(?:bind|singleton|make)/,
  /providers:\s*\[/,
  // Event patterns
  /\.on\s*\(|\.emit\s*\(|\.addEventListener/,
  /EventEmitter|@Subscribe|@Listener|@EventHandler/,
  /event\s*\(\s*['"`]/,
  // Routing patterns
  /\@Controller|\@Get|\@Post|\@Put|\@Delete|\@RequestMapping/,
  /app\.(?:get|post|put|delete|use)\s*\(/,
  /router\.(?:get|post|put|delete)\s*\(/,
  // Factory/Registry patterns
  /\.register\s*\(|\.factory\s*\(/,
  /switch\s*\([^)]*type[^)]*\)/i,
];

function fileMatchesDIPatterns(content: string): boolean {
  return DI_EVENT_PATTERNS.some((p) => p.test(content));
}

/**
 * Find files that have entities with 0 outgoing non-contains edges.
 */
function findOrphanEntityFiles(graph: GraphifyOutput): Set<string> {
  const outgoing = new Map<string, number>();
  for (const edge of graph.links) {
    if (edge.type === "contains") continue;
    outgoing.set(edge.source, (outgoing.get(edge.source) ?? 0) + 1);
  }

  const orphanFiles = new Set<string>();
  for (const node of graph.nodes) {
    if (node.type === "module" || node.type === "package") continue;
    if ((outgoing.get(node.id) ?? 0) === 0 && node.file) {
      orphanFiles.add(node.file);
    }
  }
  return orphanFiles;
}

/**
 * Find candidate files for semantic analysis: orphan entities + files
 * matching DI/event/routing/factory patterns. Provided for the caller
 * (CLI package) to use when building preformatted input.
 */
export function findCandidateFiles(
  repoPath: string,
  graph: GraphifyOutput,
  opts?: { maxFiles?: number },
): string[] {
  const maxFiles = opts?.maxFiles ?? 30;
  const orphanFiles = findOrphanEntityFiles(graph);
  const patternFiles = new Set<string>();

  for (const node of graph.nodes) {
    if (node.type !== "module" || !node.file) continue;
    try {
      const content = readFileSync(join(repoPath, node.file), "utf-8");
      if (fileMatchesDIPatterns(content)) {
        patternFiles.add(node.file);
      }
    } catch {
      /* skip unreadable */
    }
  }

  return [...new Set([...orphanFiles, ...patternFiles])].slice(0, maxFiles);
}

// ---------------------------------------------------------------------------
// Main detection function — parses preformatted edge input
// ---------------------------------------------------------------------------

/**
 * Parse and validate semantic edges from preformatted input supplied by
 * the caller. No LLM call is made here.
 *
 * The caller is responsible for:
 * 1. Detecting candidate files (see findCandidateFiles)
 * 2. Formatting {ENTITY_LIST} and {FILE_CONTENTS} per the skill template
 * 3. Obtaining edge output (e.g. via an LLM in the CLI package)
 * 4. Passing the preformatted input to this function
 */
export async function detectSemanticEdges(
  repoPath: string,
  graph: GraphifyOutput,
  edgeInput: SemanticEdgeInput,
  opts?: { maxFiles?: number },
): Promise<SemanticEdgeResult> {
  const nodeSet = new Set(graph.nodes.map((n) => n.id));
  const allEdges: GraphifyEdge[] = [];

  // Parse edges from preformatted edgesOutput
  try {
    const jsonStr = edgeInput.edgesOutput.trim();
    const jsonMatch = jsonStr.match(/```(?:json)?\s*([\s\S]*?)```/);
    const clean = jsonMatch ? jsonMatch[1].trim() : jsonStr;
    const parsed = JSON.parse(clean);

    if (parsed && Array.isArray(parsed.edges)) {
      for (const edge of parsed.edges) {
        // Validate: both source and target must exist in the graph
        if (
          typeof edge.source === "string" &&
          typeof edge.target === "string" &&
          nodeSet.has(edge.source) &&
          nodeSet.has(edge.target) &&
          edge.source !== edge.target
        ) {
          const confidence =
            typeof edge.confidence === "number"
              ? Math.min(edge.confidence, 0.95)
              : 0.75;
          if (confidence >= 0.7) {
            allEdges.push({
              source: edge.source,
              target: edge.target,
              type: edge.type || "semantic",
              confidence,
            });
          }
        }
      }
    }
  } catch {
    // Parse failure — return empty edges, don't crash pipeline
  }

  // Count distinct files referenced in the entity list for filesAnalyzed
  const filesAnalyzed = countDistinctFiles(edgeInput.entityList);

  return {
    edges: allEdges,
    filesAnalyzed,
    tokensUsed: 0, // no LLM call in stage 1
  };
}

/**
 * Estimate distinct files referenced in the entity list (each entry is
 * "id (type)" where id may contain "::" separators with a file path prefix).
 */
function countDistinctFiles(entityList: string): number {
  const files = new Set<string>();
  for (const line of entityList.split("\n")) {
    const id = line.split(" (")[0];
    const parts = id.split("::");
    if (parts.length >= 2) {
      // "file/path.ext::EntityName" — the file path is everything before
      // the last segment (the entity name).
      const filePath = parts.slice(0, -1).join("::");
      if (filePath) files.add(filePath);
    }
  }
  return files.size;
}
