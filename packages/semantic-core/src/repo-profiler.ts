/**
 * Autonomous Repo Profiler (WS-1)
 *
 * Given a list of repos with zero manual config, reads signal-dense
 * "fingerprint" files. LLM profiling is removed in stage 1 — the caller
 * (CLI package) produces RepoProfile objects and passes them to
 * buildProfileFromOutput.
 */

import {
  existsSync,
  readFileSync,
  writeFileSync,
  mkdirSync,
  readdirSync,
} from "node:fs";
import { join, basename } from "node:path";
import { createHash } from "node:crypto";
import type { RepoProfile } from "./types.ts";
import { getKnowledgeBasePath } from "./config.ts";

// ---------------------------------------------------------------------------
// Types (internal)
// ---------------------------------------------------------------------------

interface FingerprintFile {
  relativePath: string;
  content: string;
}

export interface RepoFingerprint {
  repoPath: string;
  repoName: string;
  files: FingerprintFile[];
  totalChars: number;
  fingerprintHash: string;
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const MAX_FINGERPRINT_CHARS = 6000;
const MAX_CONCURRENT = 3;
const PROFILE_FILENAME = "profile.json";

// ---------------------------------------------------------------------------
// File reading helpers
// ---------------------------------------------------------------------------

/** Safely read a file, returning null if missing or unreadable */
function safeReadFile(path: string, maxChars?: number): string | null {
  try {
    if (!existsSync(path)) return null;
    const content = readFileSync(path, "utf-8");
    return maxChars ? content.slice(0, maxChars) : content;
  } catch {
    return null;
  }
}

/** Safely read first N lines of a file */
function safeReadLines(path: string, maxLines: number): string | null {
  try {
    if (!existsSync(path)) return null;
    const content = readFileSync(path, "utf-8");
    return content.split("\n").slice(0, maxLines).join("\n");
  } catch {
    return null;
  }
}

/** Find the first existing file from a list of candidates */
function findFirst(repoPath: string, candidates: string[]): string | null {
  for (const c of candidates) {
    const full = join(repoPath, c);
    if (existsSync(full)) return c;
  }
  return null;
}

/** Find first matching glob-like pattern in a directory */
function findFirstGlob(
  repoPath: string,
  dir: string,
  ext: string,
): string | null {
  const dirPath = join(repoPath, dir);
  try {
    if (!existsSync(dirPath)) return null;
    const entries = readdirSync(dirPath);
    const match = entries.find((e) => e.endsWith(ext));
    return match ? join(dir, match) : null;
  } catch {
    return null;
  }
}

/** Strip version numbers from package.json dependencies, keeping only names */
function extractPackageJsonEssentials(raw: string): string {
  try {
    const pkg = JSON.parse(raw);
    const essentials: Record<string, unknown> = {};
    for (const key of [
      "name",
      "description",
      "scripts",
      "dependencies",
      "devDependencies",
      "peerDependencies",
    ]) {
      if (!(key in pkg)) continue;
      if (key === "scripts") {
        essentials[key] = pkg[key];
      } else if (
        typeof pkg[key] === "object" &&
        pkg[key] !== null &&
        key !== "name" &&
        key !== "description"
      ) {
        essentials[key] = Object.keys(pkg[key]);
      } else {
        essentials[key] = pkg[key];
      }
    }
    return JSON.stringify(essentials, null, 2);
  } catch {
    return raw;
  }
}

/** Extract module path + require block from go.mod */
function extractGoModEssentials(raw: string): string {
  const lines = raw.split("\n");
  const result: string[] = [];
  let inRequire = false;
  for (const line of lines) {
    if (line.startsWith("module ")) {
      result.push(line);
    } else if (line.startsWith("require")) {
      inRequire = true;
      result.push(line);
    } else if (inRequire) {
      result.push(line);
      if (line.trim() === ")") inRequire = false;
    }
  }
  return result.join("\n");
}

// ---------------------------------------------------------------------------
// Fingerprint extraction
// ---------------------------------------------------------------------------

/**
 * Extract signal-dense "fingerprint" files from a repo.
 * Reads only the files most useful for understanding what the repo does,
 * capped to ~6000 chars total. Fast — just file reads, no LLM.
 */
export async function extractFingerprint(
  repoPath: string,
): Promise<RepoFingerprint> {
  const repoName = basename(repoPath);
  const files: FingerprintFile[] = [];
  let totalChars = 0;

  function addFile(relativePath: string, content: string): boolean {
    if (totalChars + content.length > MAX_FINGERPRINT_CHARS) {
      const remaining = MAX_FINGERPRINT_CHARS - totalChars;
      if (remaining > 200) {
        files.push({ relativePath, content: content.slice(0, remaining) });
        totalChars += remaining;
      }
      return false; // budget exhausted
    }
    files.push({ relativePath, content });
    totalChars += content.length;
    return true;
  }

  // 1. README.md — first 2000 chars
  const readme = safeReadFile(join(repoPath, "README.md"), 2000);
  if (readme) addFile("README.md", readme);

  // 2. Dockerfile or docker-compose.yml — first 1500 chars
  const dockerFile = findFirst(repoPath, [
    "Dockerfile",
    "docker-compose.yml",
    "docker-compose.yaml",
  ]);
  if (dockerFile) {
    const content = safeReadFile(join(repoPath, dockerFile), 1500);
    if (content) addFile(dockerFile, content);
  }

  // 3. Main entry point detection — first 100 lines
  const entryPointCandidates = [
    "main.go",
    "src/index.ts",
    "src/main.ts",
    "src/index.js",
    "app.py",
    "main.py",
    "index.ts",
    "index.js",
  ];
  const cmdMainGo = findFirstGlob(repoPath, "cmd", "main.go");
  if (cmdMainGo) entryPointCandidates.unshift(cmdMainGo);
  const javaApp = findFirstGlob(repoPath, "src/main/java", "Application.java");
  if (javaApp) entryPointCandidates.push(javaApp);

  const entryPoint = findFirst(repoPath, entryPointCandidates);
  if (entryPoint && totalChars < MAX_FINGERPRINT_CHARS) {
    const content = safeReadLines(join(repoPath, entryPoint), 100);
    if (content) addFile(entryPoint, content);
  }

  // 4. Package manifest
  if (totalChars < MAX_FINGERPRINT_CHARS) {
    const manifestFile = findFirst(repoPath, [
      "package.json",
      "go.mod",
      "pyproject.toml",
      "Cargo.toml",
      "pom.xml",
    ]);
    if (manifestFile) {
      const raw = safeReadFile(join(repoPath, manifestFile));
      if (raw) {
        let content = raw;
        if (manifestFile === "package.json") {
          content = extractPackageJsonEssentials(raw);
        } else if (manifestFile === "go.mod") {
          content = extractGoModEssentials(raw);
        }
        addFile(manifestFile, content);
      }
    }
  }

  // 5. CI config — first workflow file, first 1000 chars
  if (totalChars < MAX_FINGERPRINT_CHARS) {
    const ciFile =
      findFirstGlob(repoPath, ".github/workflows", ".yml") ??
      findFirstGlob(repoPath, ".github/workflows", ".yaml");
    if (ciFile) {
      const content = safeReadFile(join(repoPath, ciFile), 1000);
      if (content) addFile(ciFile, content);
    }
  }

  // 6. API schemas
  if (totalChars < MAX_FINGERPRINT_CHARS) {
    const apiSchema = findFirst(repoPath, [
      "openapi.yaml",
      "openapi.json",
      "asyncapi.yaml",
    ]);
    if (apiSchema) {
      const content = safeReadFile(join(repoPath, apiSchema), 1500);
      if (content) addFile(apiSchema, content);
    }
    if (!apiSchema) {
      const protoFile =
        findFirstGlob(repoPath, "proto", ".proto") ??
        findFirstGlob(repoPath, ".", ".proto");
      if (protoFile) {
        const content = safeReadFile(join(repoPath, protoFile), 1500);
        if (content) addFile(protoFile, content);
      }
    }
  }

  // 7. Kubernetes / deploy manifests — first found, first 500 chars
  if (totalChars < MAX_FINGERPRINT_CHARS) {
    const k8sFile =
      findFirstGlob(repoPath, "k8s", ".yaml") ??
      findFirstGlob(repoPath, "k8s", ".yml") ??
      findFirstGlob(repoPath, "deploy", ".yaml") ??
      findFirstGlob(repoPath, "deploy", ".yml");
    if (k8sFile) {
      const content = safeReadFile(join(repoPath, k8sFile), 500);
      if (content) addFile(k8sFile, content);
    }
  }

  // Compute fingerprint hash from concatenated content
  const hash = createHash("sha256");
  for (const f of files) {
    hash.update(f.relativePath);
    hash.update(f.content);
  }
  const fingerprintHash = hash.digest("hex");

  return {
    repoPath,
    repoName,
    files,
    totalChars,
    fingerprintHash,
  };
}

// ---------------------------------------------------------------------------
// Profile construction from preformatted output
// ---------------------------------------------------------------------------

/**
 * Build a RepoProfile from preformatted profile output (produced by the
 * caller, e.g. an LLM in the CLI package). No LLM call is made here.
 */
export function buildProfileFromOutput(
  fingerprint: RepoFingerprint,
  output: RepoProfile,
): RepoProfile {
  return {
    name: output.name ?? fingerprint.repoName,
    role: output.role ?? "unknown",
    domain: output.domain ?? "unknown",
    description: output.description ?? "",
    technologies: output.technologies ?? [],
    exposes: output.exposes ?? [],
    consumes: output.consumes ?? [],
    entryPoints: output.entryPoints ?? [],
    profiledAt: new Date().toISOString(),
    profiledBy: output.profiledBy ?? "unknown",
    fingerprintHash: fingerprint.fingerprintHash,
  };
}

// ---------------------------------------------------------------------------
// Batch profiling
// ---------------------------------------------------------------------------

/**
 * Profile all repos in a project. Features:
 * - Caching: skips repos whose fingerprint hash hasn't changed
 * - Error handling: continues if one repo fails
 * - Storage: saves each profile to {kbPath}/{repoName}/profile.json
 *
 * Note: LLM profiling is removed in stage 1. Repos without a cached
 * profile are reported as errors — the caller (CLI package) must supply
 * profiles via buildProfileFromOutput.
 */
export async function profileProject(
  project: string,
  repos: Array<{ name: string; path: string }>,
  opts?: {
    force?: boolean;
    onProgress?: (msg: string) => void;
  },
): Promise<RepoProfile[]> {
  const progress = opts?.onProgress ?? (() => {});
  const kbPath = getKnowledgeBasePath(project);
  const profiles: RepoProfile[] = [];
  const errors: Array<{ name: string; error: string }> = [];

  progress(`Profiling ${repos.length} repos...`);

  // Extract all fingerprints first (fast, no LLM)
  const fingerprints = await Promise.all(
    repos.map(async (repo) => {
      try {
        const fp = await extractFingerprint(repo.path);
        return { repo, fingerprint: fp };
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        errors.push({ name: repo.name, error: msg });
        progress(
          `  [WARN] Failed to extract fingerprint for ${repo.name}: ${msg}`,
        );
        return null;
      }
    }),
  );

  const validFingerprints = fingerprints.filter(
    (f): f is NonNullable<typeof f> => f !== null,
  );

  // Check cache and filter repos that need profiling
  const needsProfiling: typeof validFingerprints = [];

  for (const item of validFingerprints) {
    if (opts?.force) {
      needsProfiling.push(item);
      continue;
    }

    const cached = loadCachedProfile(kbPath, item.repo.name);
    if (cached && cached.fingerprintHash === item.fingerprint.fingerprintHash) {
      progress(`  [CACHED] ${item.repo.name} (fingerprint unchanged)`);
      profiles.push(cached);
    } else {
      needsProfiling.push(item);
    }
  }

  if (needsProfiling.length === 0) {
    progress("All repos cached, no profiling needed.");
    return profiles;
  }

  progress(
    `Profiling ${needsProfiling.length} repos (${validFingerprints.length - needsProfiling.length} cached)...`,
  );

  // LLM profiling removed — cannot profile without preformatted output.
  // Report each unprofiled repo as an error.
  for (const item of needsProfiling) {
    errors.push({
      name: item.repo.name,
      error:
        "LLM profiling removed in stage 1 — provide a RepoProfile via buildProfileFromOutput",
    });
    progress(`  [WARN] Cannot profile ${item.repo.name}: LLM removed.`);
  }

  if (errors.length > 0) {
    progress(
      `Completed with ${errors.length} error(s): ${errors.map((e) => e.name).join(", ")}`,
    );
  }

  return profiles;
}

// ---------------------------------------------------------------------------
// Cache / persistence
// ---------------------------------------------------------------------------

/** Load a cached profile from the KB directory */
function loadCachedProfile(
  kbPath: string,
  repoName: string,
): RepoProfile | null {
  const profilePath = join(kbPath, repoName, PROFILE_FILENAME);
  try {
    if (!existsSync(profilePath)) return null;
    const raw = readFileSync(profilePath, "utf-8");
    return JSON.parse(raw) as RepoProfile;
  } catch {
    return null;
  }
}

/** Save a profile to disk under {kbPath}/{repoName}/profile.json */
function saveProfileToDisk(
  kbPath: string,
  repoName: string,
  profile: RepoProfile,
): void {
  const repoDir = join(kbPath, repoName);
  mkdirSync(repoDir, { recursive: true });
  const profilePath = join(repoDir, PROFILE_FILENAME);
  writeFileSync(profilePath, JSON.stringify(profile, null, 2), "utf-8");
}

/**
 * Load a cached profile for a single repo.
 * Returns null if no cached profile exists.
 */
export function loadProfile(
  project: string,
  repoName: string,
  kbPath: string = getKnowledgeBasePath(project),
): RepoProfile | null {
  const profilePath = join(kbPath, repoName, PROFILE_FILENAME);
  try {
    if (!existsSync(profilePath)) return null;
    const raw = readFileSync(profilePath, "utf-8");
    return JSON.parse(raw) as RepoProfile;
  } catch {
    return null;
  }
}

/**
 * Load all cached profiles for a project.
 * Scans the project's knowledge base directory for profile.json files.
 */
export function loadAllProfiles(
  project: string,
  kbPath: string = getKnowledgeBasePath(project),
): RepoProfile[] {
  const profiles: RepoProfile[] = [];

  try {
    if (!existsSync(kbPath)) return profiles;
    const entries = readdirSync(kbPath, { withFileTypes: true });

    for (const entry of entries) {
      if (!entry.isDirectory()) continue;
      const profilePath = join(kbPath, entry.name, PROFILE_FILENAME);
      try {
        if (!existsSync(profilePath)) continue;
        const raw = readFileSync(profilePath, "utf-8");
        const profile = JSON.parse(raw) as RepoProfile;
        profiles.push(profile);
      } catch {
        // Skip malformed profile files
      }
    }
  } catch {
    // KB directory doesn't exist or isn't readable
  }

  return profiles;
}
