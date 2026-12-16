/**
 * WS-2: Service Mesh Inference
 *
 * After all repos are profiled (WS-1 produces RepoProfile objects), this module
 * infers the service mesh — how services connect to each other. It replaces the
 * manual `connects:` section in project.yaml.
 *
 * Phase A: Deterministic bottom-up matching of exposed/consumed endpoints.
 *
 * Phase B (LLM gap-filling) is removed in stage 1 — no runLLM dependency.
 */

import type { RepoProfile, ServiceEndpoint, CrossRepoEdge } from "./types.ts";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const SEPARATOR = "/";

/**
 * Normalize a topic, path, or identifier for fuzzy matching.
 * - Lowercase
 * - Replace dots, dashes, underscores with a common separator
 * - Strip leading/trailing slashes
 * - Strip version prefixes like /api/v1/ or /api/v2/
 */
export function normalizeIdentifier(id: string): string {
  let normalized = id.toLowerCase();

  // Replace common separators with a single canonical separator
  normalized = normalized.replace(/[.\-_]+/g, SEPARATOR);

  // Strip leading/trailing slashes
  normalized = normalized.replace(/^\/+|\/+$/g, "");

  // Strip version prefixes: api/v1/, api/v2/, v1/, etc.
  normalized = normalized.replace(/^(?:api\/)?v\d+\//i, "");

  // Normalize path params: :id, {id}, <id> -> :param
  normalized = normalized.replace(/:[a-zA-Z_]+/g, ":param");
  normalized = normalized.replace(/\{[a-zA-Z_]+\}/g, ":param");
  normalized = normalized.replace(/<[a-zA-Z_]+>/g, ":param");

  return normalized;
}

/**
 * Return a 0-1 similarity score between two identifiers.
 * - Exact match after normalization -> 1.0
 * - One is a substring of the other -> 0.8
 * - Jaccard similarity on path segments -> 0-0.7
 */
export function identifierSimilarity(a: string, b: string): number {
  const na = normalizeIdentifier(a);
  const nb = normalizeIdentifier(b);

  // Exact match
  if (na === nb) return 1.0;

  // Substring match (one contains the other)
  if (na.includes(nb) || nb.includes(na)) return 0.8;

  // Jaccard similarity on path segments
  const segsA = new Set(na.split(SEPARATOR).filter(Boolean));
  const segsB = new Set(nb.split(SEPARATOR).filter(Boolean));

  if (segsA.size === 0 || segsB.size === 0) return 0;

  let intersection = 0;
  for (const seg of segsA) {
    if (segsB.has(seg)) intersection++;
  }

  const union = new Set([...segsA, ...segsB]).size;
  return Math.min(0.7, intersection / union);
}

// ---------------------------------------------------------------------------
// Phase A: Deterministic endpoint matching
// ---------------------------------------------------------------------------

/** Mapping from endpoint type pair to edge type and base confidence */
interface MatchRule {
  producerType: ServiceEndpoint["type"];
  consumerType: ServiceEndpoint["type"];
  edgeType: CrossRepoEdge["edgeType"];
  baseConfidence: number;
  /** Minimum similarity threshold to produce an edge */
  threshold: number;
}

const MATCH_RULES: MatchRule[] = [
  // Kafka: producer -> consumer on same topic
  {
    producerType: "kafka-producer",
    consumerType: "kafka-consumer",
    edgeType: "kafka",
    baseConfidence: 0.95,
    threshold: 0.8,
  },

  // HTTP: exposed path -> consumed path
  {
    producerType: "http",
    consumerType: "http",
    edgeType: "http",
    baseConfidence: 0.85,
    threshold: 0.6,
  },

  // gRPC: exposed service -> consumed service
  {
    producerType: "grpc",
    consumerType: "grpc",
    edgeType: "grpc",
    baseConfidence: 0.95,
    threshold: 0.8,
  },

  // Database: shared table references
  {
    producerType: "database",
    consumerType: "database",
    edgeType: "database",
    baseConfidence: 0.8,
    threshold: 0.8,
  },

  // Redis: shared key patterns
  {
    producerType: "redis",
    consumerType: "redis",
    edgeType: "redis",
    baseConfidence: 0.75,
    threshold: 0.7,
  },

  // S3: shared bucket identifiers
  {
    producerType: "s3",
    consumerType: "s3",
    edgeType: "s3",
    baseConfidence: 0.8,
    threshold: 0.8,
  },
];

/**
 * Phase A: Bottom-up deterministic matching of endpoints across repos.
 * Matches `exposes` from one repo with `consumes` from another using
 * type-specific rules and fuzzy identifier comparison.
 */
export function matchEndpoints(profiles: RepoProfile[]): CrossRepoEdge[] {
  const edges: CrossRepoEdge[] = [];
  const seen = new Set<string>();

  for (const rule of MATCH_RULES) {
    // Database/Redis/S3: bidirectional — both sides "consume" the same resource.
    // Use exposes-to-exposes matching as well as exposes-to-consumes.
    const isBidirectional = ["database", "redis", "s3"].includes(
      rule.producerType,
    );

    for (let i = 0; i < profiles.length; i++) {
      for (let j = 0; j < profiles.length; j++) {
        if (i === j) continue;

        const repoA = profiles[i];
        const repoB = profiles[j];

        // For bidirectional resources, only match i < j to avoid duplicates
        if (isBidirectional && i > j) continue;

        // Collect endpoints by matching type
        const exposedA = repoA.exposes.filter(
          (e) => e.type === rule.producerType,
        );
        const consumedB = isBidirectional
          ? // For shared resources, also look in exposes of the other repo
            [
              ...repoB.consumes.filter((e) => e.type === rule.consumerType),
              ...repoB.exposes.filter((e) => e.type === rule.producerType),
            ]
          : repoB.consumes.filter((e) => e.type === rule.consumerType);

        for (const exposed of exposedA) {
          for (const consumed of consumedB) {
            const similarity = identifierSimilarity(
              exposed.identifier,
              consumed.identifier,
            );
            if (similarity < rule.threshold) continue;

            const confidence = rule.baseConfidence * similarity;
            const edgeKey = `${repoA.name}:${repoB.name}:${rule.edgeType}:${normalizeIdentifier(exposed.identifier)}`;

            if (seen.has(edgeKey)) continue;
            seen.add(edgeKey);

            edges.push({
              sourceRepo: repoA.name,
              sourceNode: exposed.identifier,
              targetRepo: repoB.name,
              targetNode: consumed.identifier,
              edgeType: rule.edgeType,
              evidence: `${repoA.name} exposes ${exposed.type}:${exposed.identifier} matched with ${repoB.name} ${isBidirectional ? "exposes" : "consumes"} ${consumed.type}:${consumed.identifier} (similarity: ${similarity.toFixed(2)})`,
              confidence: Math.round(confidence * 100) / 100,
            });
          }
        }
      }
    }
  }

  return edges;
}

// ---------------------------------------------------------------------------
// Main entry point
// ---------------------------------------------------------------------------

/**
 * Infer the service mesh from a set of repo profiles.
 *
 * 1. Phase A: Deterministic endpoint matching (no LLM)
 * 2. Identify orphan repos (no connections)
 * 3. Phase B: LLM gap-filling — removed in stage 1 (no runLLM)
 * 4. Merge and deduplicate edges
 *
 * @returns All inferred CrossRepoEdge connections
 */
export async function inferServiceMesh(
  profiles: RepoProfile[],
  opts?: {
    model?: string;
    provider?: "claude" | "gemini";
    onProgress?: (msg: string) => void;
    skipLlm?: boolean;
  },
): Promise<CrossRepoEdge[]> {
  const progress = opts?.onProgress ?? (() => {});

  // Phase A: Deterministic matching
  progress(`Matching endpoints across ${profiles.length} repos...`);
  const deterministicEdges = matchEndpoints(profiles);
  progress(`Phase A: Found ${deterministicEdges.length} deterministic edges.`);

  // Phase B: LLM gap-filling removed — no runLLM available.
  const orphanCount = deterministicEdges.length
    ? profiles.filter(
        (p) =>
          !deterministicEdges.some(
            (e) => e.sourceRepo === p.name || e.targetRepo === p.name,
          ),
      ).length
    : profiles.length;

  if (orphanCount > 0) {
    progress(
      `Phase B: ${orphanCount} orphan repo(s) detected. LLM gap-filling removed in stage 1 — deterministic edges only.`,
    );
  }

  // Merge and deduplicate
  const deduped = deduplicateEdges(deterministicEdges);

  progress(
    `Service mesh: ${deduped.length} total edges (${deterministicEdges.length} deterministic, 0 LLM-inferred).`,
  );
  return deduped;
}

/**
 * Deduplicate edges by (sourceRepo, targetRepo, edgeType, normalizedIdentifier).
 * When duplicates exist, keep the one with higher confidence.
 */
function deduplicateEdges(edges: CrossRepoEdge[]): CrossRepoEdge[] {
  const map = new Map<string, CrossRepoEdge>();

  for (const edge of edges) {
    const key = [
      edge.sourceRepo,
      edge.targetRepo,
      edge.edgeType,
      normalizeIdentifier(edge.sourceNode),
      normalizeIdentifier(edge.targetNode),
    ].join("::");

    const existing = map.get(key);
    if (!existing || edge.confidence > existing.confidence) {
      map.set(key, edge);
    }
  }

  return Array.from(map.values());
}
