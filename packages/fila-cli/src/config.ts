// Thin wrapper around `loadKnowledgeConfig(project)` from semantic-core.
// Resolves the fila home dir (FILAMENT_HOME or ~/.fila) and the project YAML.

import { existsSync } from "node:fs";
import { join } from "node:path";
import { homedir } from "node:os";
import { loadKnowledgeConfig, type KnowledgeConfig } from "@darkshapes/semantic-core";

export interface FilaConfig extends KnowledgeConfig {
  home: string;
  configPath?: string;
}

const DEFAULT_HOME = join(homedir(), ".fila");

export function resolveHome(): string {
  return process.env.FILAMENT_HOME ?? DEFAULT_HOME;
}

export function projectConfigPath(project: string): string {
  return join(resolveHome(), "projects", project, "project.yaml");
}

export function loadFilaConfig(project: string): FilaConfig {
  const home = resolveHome();
  const config = loadKnowledgeConfig(project);
  const factoryPath = join(home, "projects", project, "factory.yaml");
  const projectPath = projectConfigPath(project);
  let configPath: string | undefined;
  if (existsSync(factoryPath)) configPath = factoryPath;
  else if (existsSync(projectPath)) configPath = projectPath;
  return { ...config, home, configPath };
}
