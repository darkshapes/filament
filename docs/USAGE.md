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
  index   Build, inspect, or reset the semantic index for a repository
  trace   Trace blast radius / dependencies using natural-language search
  report  General repository information. Structure, architecture graph, and index statistics
  config  Manage filament configuration (see `docs/FILA-TOML.md`)
  model   Download, inspect, and manage embedding/reranker models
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

| Short | Long                | Description                                                                      | Commands                             |
| ----- | ------------------- | -------------------------------------------------------------------------------- | ------------------------------------ |
| `-m`  | `--max-results`     | Maximum total hits (`search`) or seed count (`trace`)                            | `search`, `trace`                    |
| `-a`  | `--attached`        | Take seeds from a `fila search -f json` document on stdin                        | `trace`                              |
| `-c`  | `--content`         | Show full chunk content instead of snippets (text format)                        | `search`                             |
| `-n`  | `--narrow`          | Narrow results to files named by a candidate document (`FILE`, or `-` for stdin) | `search`                             |
| `-b`  | `--max-bytes`       | Bound the emitted JSON document to N bytes                                       | `search`                             |
| `-j`  | `--json-metadata`   | Emit only result metadata: path, line range, kind, score (JSON format)           | `search`                             |
| `-e`  | `--embedder`        | Embedding model override (must match the index's model)                          | `search`, `index init`               |
| `-l`  | `--locate`          | Show file paths only, like `grep -l` (text format)                               | `search`                             |
| `-o`  | `--vector-only`     | Use vector-only search (disable hybrid FTS)                                      | `search`                             |
| `-r`  | `--rerank`          | Enable neural reranking                                                          | `search`                             |
| `-t`  | `--rerank-top`      | Number of top results to rerank                                                  | `search`                             |
| `-x`  | `--expand`          | Expand each hit with graph neighbors (callers, callees, siblings)                | `search`                             |
| `-u`  | `--update`          | Force re-index of changed files before searching                                 | `search`                             |
| `-d`  | `--depth`           | Maximum traversal depth (unbounded by default)                                   | `trace`                              |
| `-s`  | `--seed-entry`      | Also seed from detected entry points                                             | `trace`                              |
| `-g`  | `--global`          | Index into the shared global store instead of `<repo>/.fila.db`                  | `index init`                         |
| `-i`  | `--ignore`          | Additional directories/files/glob patterns to ignore                             | `report`                             |
| `-o`  | `--output`          | Directory to write full grahm report artifacts into (creates it if missing)      | `report`                             |
| `-p`  | `--path`            | Repository path (defaults to the current directory)                              | `search`, `trace`                    |
| `-f`  | `--format`          | Output document format (`text` or `json`)                                        | all commands                         |
| `-v`  | `--verbose`         | Verbose diagnostic logging on stderr                                             | all commands                         |
| `-q`  | `--quiet`           | Suppress non-essential output (implied by `--format json`)                       | all commands                         |
|       | `--force`           | Fully regenerate an existing `fila.toml`                                         | `config init`                        |
|       | `--force`           | Wipe an existing index (after confirmation) and re-index from scratch            | `index init`                         |
|       | `--force`           | Replace the cached default model with a fresh download                           | `model init`                         |
|       | `--per-file`        | Maximum matches shown per file (text format)                                     | `search`                             |
|       | `--scores`          | Include timing breakdown                                                         | `search`                             |
|       | `--rrf-k`           | RRF k parameter for score fusion                                                 | `search`                             |
|       | `--filter-path`     | Filter results to files under this path (e.g. `src/`)                            | `search`                             |
|       | `--config`          | Path to a specific `fila.toml` configuration                                     | `search`, `index`, `report`, `trace` |
|       | `--dry-run`         | Report what would be indexed without writing anything                            | `index init`                         |
|       | `--no-hash`         | Skip BLAKE3 file fingerprinting                                                  | `report`                             |
|       | `--no-index`        | Skip the dgrep index statistics section                                          | `report`                             |
|       | `--follow-symlinks` | Follow symlinks during the scan (off by default for security)                    | `report`                             |
|       | `<repository>`      | Positional repository path (defaults to the current directory)                   | `report`                             |
|       | `<path>`            | Positional repository path (defaults to the current directory)                   | `index init`, `index show`           |
|       | `<query>`           | Positional natural-language query (required for `search`)                        | `search`, `trace`                    |

`index`, `config`, and `model` are command groups: each requires a subcommand
(`init`/`show`, etc.); running one bare prints its help. Full command tree and
JSON shapes: [CLI.md](CLI.md)

### Index Progress Bar

`fila index init` reports progress in three modes:

| Mode              | Behavior                                           |
| ----------------- | -------------------------------------------------- |
| default           | embeddings progress bar (terminal output only)     |
| `-v`              | Per-file and per-batch text lines, no progress bar |
| `-q` or `-f json` | JSON documents only on stdout, no progress bar     |

## Advanced Chaining

- `search` output can feed `trace --attached`
- a `report` candidate document narrows `search` with `-n`

automated runs can generate compact documents with no diagnostics

- `-f json -q` or `-j` for metadata-only hits
- `-b N` to bound document size

Example:

```zsh
fila report -o .fila -f json
fila search "auth middleware" -n .fila/ARCHITECTURE.json -f json -q \
  | fila trace --attached -d 2 -f json -q \
  | jq -c '{impacted: [.impacted[].name]}'
```

Full chains, JSON shapes, and `jq` recipes: [PIPES.md](PIPES.md)
