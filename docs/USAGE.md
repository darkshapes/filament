---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Command line help instructions
---

# Usage

## Basic Commands

```zsh
filament ultralight code analysis

Usage: fila [OPTIONS] <COMMAND>

Commands:
  search  Search an indexed codebase using natural language
  index   Build or update the semantic index for a repository
  trace   Trace blast radius / dependencies using natural-language search
  report  General repository information. Structure, architecture graph, and index statistics
  config  Manage filament configuration (see `docs/FILA-TOML.md`)
  model   List, download, and inspect embedding/reranker models
  help    Print this message or the help of the given subcommand(s)

Options:
  -v, --verbose  Verbose diagnostic logging on stderr
  -q, --quiet    Suppress non-essential output (implied by --format json)
  -h, --help     Print help
  -V, --version  Print version
```

## Arguments

Single-letter short arguments are tuned for 'hot-path' piping.

Structural options use the spelled out form of arguments.

| Short | Long              | description |
| ----- | ----------------- | ----------- |
| `-m`  | `--max-results`   |             |
| `-a`  |                   |             |
| `-c`  | `--content`       |             |
| `-C`  |                   |             |
| `-b`  |                   |             |
| `-j`  | `--json-metadata` |             |
| `-e`  | `--embedder       |

## Advanced Chaining

- `search` output can feed `trace --attached`
- a `report` candidate document narrows `search` with `-C`

automated runs can generate compact documents with no diagnostics

- `-f json -q` or `-j` for metadata-only hits
- `-b N` to bound document size

Example:

```zsh
fila report -o .fila -f json
fila search "auth middleware" -C .fila/ARCHITECTURE.json -f json -q \
  | fila trace --attached -d 2 -f json -q \
  | jq -c '{impacted: [.impacted[].name]}'
```

Full chains, JSON shapes, and `jq` recipes: [PIPES.md](PIPES.md)
