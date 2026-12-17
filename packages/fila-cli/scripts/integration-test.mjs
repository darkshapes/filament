// Phase 6 — integration test: index → embed → query on a fixture repo.
//
// Usage:
//   node scripts/integration-test.mjs
//
// Exits non-zero if any step fails.

import { execSync } from "node:child_process";
import { mkdtempSync, writeFileSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";

const FILA = join(process.cwd(), "dist", "index.js");
const PROJECT = "inttest";
const FIXTURE_DIR = mkdtempSync(join(tmpdir(), "fila-inttest-"));

// --- Build a small fixture repo --------------------------------------------
mkdirSync(join(FIXTURE_DIR, "src"));
writeFileSync(
  join(FIXTURE_DIR, "src", "greeter.ts"),
  `export function greet(name: string): string {
  return "Hello, " + name;
}

export function farewell(name: string): string {
  return "Goodbye, " + name;
}
`,
);
writeFileSync(
  join(FIXTURE_DIR, "package.json"),
  JSON.stringify({ name: "fixture", version: "1.0.0" }),
);

const FILAMENT_HOME = join(FIXTURE_DIR, ".fila");

function run(args) {
  return execSync(
    `FILAMENT_HOME="${FILAMENT_HOME}" FILA_HOME="${FILAMENT_HOME}" node "${FILA}" ${args.join(" ")}`,
    { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] },
  ).toString();
}

function check(cond, msg) {
  if (!cond) {
    console.error(`FAIL: ${msg}`);
    process.exit(1);
  }
  console.log(`PASS: ${msg}`);
}

// --- 1. fila index ---------------------------------------------------------
console.log("\n== fila index ==");
const indexOut = run([
  "index",
  "--project",
  PROJECT,
  "--repos",
  FIXTURE_DIR,
  "--progress",
]);
console.log(indexOut);
check(indexOut.includes("Build KB complete"), "index produces Build KB complete");
check(indexOut.includes("chunks path:"), "index reports chunks path");
const kbDir = join(FILAMENT_HOME, "knowledge-base", PROJECT);
check(
  readFileSync(join(kbDir, "chunks.json"), "utf8").length > 0,
  "chunks.json exists and non-empty",
);
check(
  readFileSync(join(kbDir, "system_graph_v2.json"), "utf8").length > 0,
  "system_graph_v2.json exists and non-empty",
);

// --- 2. fila embed ---------------------------------------------------------
console.log("\n== fila embed ==");
const embedOut = run(["embed", "--project", PROJECT, "--progress"]);
console.log(embedOut);
check(embedOut.includes("Embed complete"), "embed produces Embed complete");

// --- 3. fila query ---------------------------------------------------------
console.log("\n== fila query ==");
const queryOut = run([
  "query",
  "--project",
  PROJECT,
  "--query",
  "greet function",
  "--mode",
  "bm25",
  "--output",
  "text",
]);
console.log(queryOut);
check(queryOut.includes("Query: greet function"), "query echoes the query");
check(queryOut.includes("greeter.ts"), "query returns chunks from fixture");

// --- 4. fila query json ----------------------------------------------------
console.log("\n== fila query json ==");
const queryJsonOut = run([
  "query",
  "--project",
  PROJECT,
  "--query",
  "greet",
  "--mode",
  "bm25",
  "--output",
  "json",
]);
const queryJson = JSON.parse(queryJsonOut);
check(Array.isArray(queryJson.chunks), "json output has chunks array");
check(queryJson.chunks.length > 0, "json output returns at least one chunk");

// --- 5. invalid input exits non-zero ---------------------------------------
console.log("\n== invalid input ==");
try {
  run(["index", "--project", PROJECT]);
  check(false, "missing --repos should fail");
} catch (err) {
  check(err.message.includes("Missing required"), "missing --repos errors");
}

console.log("\nAll integration checks passed.");
process.exit(0);
