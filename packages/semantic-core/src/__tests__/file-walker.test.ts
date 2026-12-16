import { describe, it, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync, rmSync, existsSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { randomBytes } from "node:crypto";
import {
  filterIndexableFiles,
  getIndexFileDiagnostics,
  walkDir,
} from "../file-walker.js";

function createTempDir(): string {
  const dir = join(
    tmpdir(),
    `file-walker-test-${randomBytes(6).toString("hex")}`,
  );
  mkdirSync(dir, { recursive: true });
  return dir;
}

function cleanupDir(dir: string): void {
  if (existsSync(dir)) rmSync(dir, { recursive: true, force: true });
}

describe("file walker filtering", () => {
  let tempDir: string;

  beforeEach(() => {
    tempDir = createTempDir();
  });

  afterEach(() => {
    cleanupDir(tempDir);
  });

  it("respects the repo-local git exclude file", () => {
    mkdirSync(join(tempDir, ".git", "info"), { recursive: true });
    writeFileSync(
      join(tempDir, ".git", "info", "exclude"),
      "ignored-local.ts\n",
    );
    writeFileSync(
      join(tempDir, "ignored-local.ts"),
      "export const ignored = true;",
    );
    writeFileSync(join(tempDir, "kept.ts"), "export const kept = true;");

    const files = [join(tempDir, "ignored-local.ts"), join(tempDir, "kept.ts")];
    const filtered = filterIndexableFiles(tempDir, files).map((file) =>
      file.replace(/\\/g, "/"),
    );

    assert.ok(
      filtered.some((file) => file.endsWith("/kept.ts")),
      "Unignored file should be indexed",
    );
    assert.ok(
      !filtered.some((file) => file.endsWith("/ignored-local.ts")),
      "Local exclude file should hide matching files",
    );

    const diagnostics = getIndexFileDiagnostics(tempDir);
    assert.ok(
      diagnostics.skippedByGitignore.includes("ignored-local.ts"),
      "Local exclude matches should be reported with git ignore exclusions",
    );
  });

  it("honors local exclude negation patterns", () => {
    mkdirSync(join(tempDir, ".git", "info"), { recursive: true });
    mkdirSync(join(tempDir, "generated"));
    writeFileSync(
      join(tempDir, ".git", "info", "exclude"),
      "generated/*\n!generated/keep.ts\n",
    );
    writeFileSync(
      join(tempDir, "generated", "drop.ts"),
      "export const drop = true;",
    );
    writeFileSync(
      join(tempDir, "generated", "keep.ts"),
      "export const keep = true;",
    );

    const files = [
      join(tempDir, "generated", "drop.ts"),
      join(tempDir, "generated", "keep.ts"),
    ];
    const filtered = filterIndexableFiles(tempDir, files).map((file) =>
      file.replace(/\\/g, "/"),
    );

    assert.ok(
      !filtered.some((file) => file.endsWith("/generated/drop.ts")),
      "Excluded file should be skipped",
    );
    assert.ok(
      filtered.some((file) => file.endsWith("/generated/keep.ts")),
      "Negated local exclude should be indexed",
    );
  });

  it("lets index.ignore force-include files hidden by local exclude", () => {
    mkdirSync(join(tempDir, ".git", "info"), { recursive: true });
    writeFileSync(
      join(tempDir, ".git", "info", "exclude"),
      "local-hidden.ts\n",
    );
    writeFileSync(join(tempDir, "index.ignore"), "!local-hidden.ts\n");
    writeFileSync(
      join(tempDir, "local-hidden.ts"),
      "export const visible = true;",
    );

    const filtered = filterIndexableFiles(tempDir, [
      join(tempDir, "local-hidden.ts"),
    ]);

    assert.equal(
      filtered.length,
      1,
      "index.ignore force-include should override local exclude",
    );
  });

  it("skips low-value config folders and dotfiles by default", () => {
    mkdirSync(join(tempDir, "src"));
    mkdirSync(join(tempDir, ".github", "workflows"), { recursive: true });
    mkdirSync(join(tempDir, ".changeset"));
    mkdirSync(join(tempDir, ".husky"));
    mkdirSync(join(tempDir, ".roo"));
    mkdirSync(join(tempDir, ".vscode"));
    writeFileSync(join(tempDir, "src", "kept.ts"), "export const kept = true;");
    writeFileSync(join(tempDir, ".github", "workflows", "ci.yml"), "name: ci");
    writeFileSync(join(tempDir, ".changeset", "config.json"), "{}");
    writeFileSync(join(tempDir, ".husky", "pre-commit"), "npm test");
    writeFileSync(join(tempDir, ".roo", "settings.json"), "{}");
    writeFileSync(join(tempDir, ".vscode", "settings.json"), "{}");
    for (const name of [
      ".dockerignore",
      ".gitattributes",
      ".git-blame-ignore-revs",
      ".gitconfig",
      ".nvmrc",
      ".prettierrc.json",
      ".rooignore",
      ".roomodes",
      ".tool-versions",
    ]) {
      writeFileSync(join(tempDir, name), "ignored");
    }

    const files: string[] = [];
    walkDir(tempDir, files);
    const rel = files.map((file) =>
      file
        .replace(tempDir, "")
        .replace(/^[\\/]/, "")
        .replace(/\\/g, "/"),
    );

    assert.deepEqual(rel, ["src/kept.ts"]);
  });
});
