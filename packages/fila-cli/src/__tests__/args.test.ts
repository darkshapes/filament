// Unit tests for the fila-cli argument parser.

import { describe, it } from "node:test";
import assert from "node:assert/strict";

import {
  parseArgs,
  requiredString,
  optionalString,
  flag,
  commaList,
  type ParseResult,
} from "../args.ts";

describe("parseArgs", () => {
  it("parses positional args", () => {
    const { args, positionals }: ParseResult = parseArgs(["index"]);
    assert.equal(positionals[0], "index");
    assert.equal(args.size, 0);
  });

  it("parses --flag as true", () => {
    const { args } = parseArgs(["--quiet"]);
    assert.equal(flag(args, "quiet"), true);
  });

  it("parses --key value", () => {
    const { args } = parseArgs(["--project", "demo"]);
    assert.equal(requiredString(args, "project"), "demo");
  });

  it("parses --key=value", () => {
    const { args } = parseArgs(["--project=demo"]);
    assert.equal(requiredString(args, "project"), "demo");
  });

  it("parses multiple flags and options", () => {
    const { args } = parseArgs([
      "--project",
      "demo",
      "--repos",
      "/a,/b",
      "--force",
      "--quiet",
    ]);
    assert.equal(requiredString(args, "project"), "demo");
    assert.equal(requiredString(args, "repos"), "/a,/b");
    assert.equal(flag(args, "force"), true);
    assert.equal(flag(args, "quiet"), true);
  });

  it("commaList splits and trims", () => {
    assert.deepEqual(commaList("/a, /b,/c "), ["/a", "/b", "/c"]);
  });

  it("requiredString throws on missing", () => {
    const { args } = parseArgs([]);
    assert.throws(() => requiredString(args, "project"), /Missing required/);
  });

  it("optionalString returns undefined for missing", () => {
    const { args } = parseArgs([]);
    assert.equal(optionalString(args, "reranker"), undefined);
  });
});
