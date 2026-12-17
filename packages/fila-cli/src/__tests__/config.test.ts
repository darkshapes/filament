// Unit tests for fila-cli config loading.

import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { join } from "node:path";
import { homedir } from "node:os";

import { resolveHome, projectConfigPath, type FilaConfig } from "../config.ts";

describe("config", () => {
  it("resolveHome defaults to ~/.fila", () => {
    const prev = process.env.FILAMENT_HOME;
    delete process.env.FILAMENT_HOME;
    try {
      assert.equal(resolveHome(), join(homedir(), ".fila"));
    } finally {
      if (prev !== undefined) process.env.FILAMENT_HOME = prev;
      else delete process.env.FILAMENT_HOME;
    }
  });

  it("resolveHome respects FILAMENT_HOME", () => {
    process.env.FILAMENT_HOME = "/custom/fila/home";
    try {
      assert.equal(resolveHome(), "/custom/fila/home");
    } finally {
      delete process.env.FILAMENT_HOME;
    }
  });

  it("projectConfigPath builds under home", () => {
    process.env.FILAMENT_HOME = "/tmp/fila-test-home";
    try {
      assert.equal(
        projectConfigPath("demo"),
        join("/tmp/fila-test-home", "projects", "demo", "project.yaml"),
      );
    } finally {
      delete process.env.FILAMENT_HOME;
    }
  });
});
