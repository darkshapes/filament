# BRAHM CLI Command Reference (Stages 01–02)

All commands follow `brahm [--verbose] <subcommand>`.

## Global Flags
- `--help`, `-h`: Display command help tree.
- `--version`, `-V`: Print engine version.
- `--verbose`, `-v`: Enable `brahm=debug,info` structured logs.

## Stage 01 — Repository Analysis
- `brahm init [path] [--force]` — Initialize `brahm.toml`.
- `brahm scan <repository> [--format terminal|json|markdown|all] [--output <dir>] [--exclude <pattern>] [--config <toml>] [--no-hash] [--follow-symlinks]` — Run read-only Stage 01 repository analysis and emit repository inventory, language stats, frameworks, and BLAKE3 hashes.

## Stage 02 — Code Intelligence & Architecture
- `brahm arch <repository> ...` / `brahm architecture analyze <repository> ...` — Execute Stage 01 + Stage 02 deep code intelligence and emit `BRAHM_ARCHITECTURE.*`, `BRAHM_DEPENDENCY_GRAPH.json`, and `BRAHM_SYMBOL_INDEX.json`.
