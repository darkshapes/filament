---
language:
  - en
library_name: filament
license_name: blessing
description: Explicit CLI schema for the fila command tree
---
 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

# CLI Schema

The explicit command tree of the `fila` binary. Every command group takes a required subcommand.
Running a group without arguments prints its help (code 2 exit).

JSON document output always carries `schema_version` as the first key. A mismatch between producer and consumer is a hard error

[PIPES.md](PIPES.md) contracts and command chaining recipes, [SCHEMA.md](SCHEMA.md) info on version checks.

<!-- BEGIN GENERATED: cli-flags | Auto-generated snippet. Do not edit between markers. -->
## `fila`

filament ultralight code analysis

### `fila search`

Search an indexed codebase using natural language. Vector → BM25 → RRF Fusion → (Optional) Reranking

| Option | Description | Default |
| ------ | ----------- | ------- |
| query | Natural-language query (e.g. "where do we handle authentication?") | - |
| `-m`, `--max-results` | Maximum total results (default: `search.max_results` from config, else `25``) | - |
| `--per-file` | Maximum matches shown per file (text format) | `1` |
| `-c`, `--content` | Show full chunk content instead of snippets (text format) | - |
| `--scores` | Include timing breakdown | - |
| `-l`, `--locate` | Show file paths only, like grep -l (text format) | - |
| `-j`, `--json-metadata` | Emit only result metadata: path, line range, kind, score (JSON format) | - |
| `-b`, `--max-bytes` | Bound the emitted JSON document to N bytes (truncate content first, then drop trailing results; JSON format only) | - |
| `--vector-only` | Use vector-only search, disabling hybrid FTS. (default: `search.vector_only` from config, else `false``) | - |
| `--rrf-k` | RRF k parameter for score fusion (default: `search.rrf_k` from config, else `20``) | - |
| `-r`, `--rerank` | Enable neural reranking (default: `search.rerank` from config, else `false`) | - |
| `-t`, `--rerank-top` | Number of top results to rerank (default: `search.rerank_top` from config, else `50``) | - |
| `--filter-path` | Filter results to files under this path (e.g. "src/") | - |
| `-g`, `--filter-glob` | Keep only results whose file path matches this glob (repeatable, OR'd;  e.g. "src/**/*.rs") | - |
| `-n`, `--narrow` | Narrow results to files named by a candidate document | - |
| `--blast` | Analyze the blast radius of each hit's symbol using the graph | - |
| `--graph-only` | Look up an exact symbol name and traverse the graph; skip semantic search. Requires `--blast`` | - |
| `--via` | Comma-separated edge kinds the blast traversal may follow (requires `--blast`) | - |
| `-d`, `--depth` | Maximum traversal depth (`-1` walks every depth; requires `--blast`) | `1` |
| `-s`, `--seed-entry` | Also seed from detected entry points (requires `--blast`) | - |
| `-e`, `--embedder` | Embedding model override (must match the index's model; default: `index.model` from config, else the index's own model) | - |
| `-p`, `--path` | Repository to search (default: current directory) | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |
| `-u`, `--update` | Update changed files in an existing index before searching | - |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

### `fila index`

Build, inspect, or reset the semantic index for a repository

| Option | Description | Default |
| ------ | ----------- | ------- |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

#### `fila index init`

Index a repository. Incremental by default, use `--force`` to overwrite an existing index

| Option | Description | Default |
| ------ | ----------- | ------- |
| path | Repository to index (default: current directory) | - |
| `--force` | Wipe an existing index and rebuilds from scratch | - |
| `--dry-run` | Report what would be indexed without writing anything | - |
| `--global` | Index into the shared global store instead of <repo>/.fila.db | - |
| `-e`, `--embedder` | Embedding model to use | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |

#### `fila index show`

Print index statistics for a repository

| Option | Description | Default |
| ------ | ----------- | ------- |
| path | Repository to show statistics for (default: current directory) | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |

### `fila report`

Repository report: structure, architecture graph, and index statistics

| Option | Description | Default |
| ------ | ----------- | ------- |
| `--dir` | Directory to write full report artifacts into (creates it if missing) | - |
| `--filter-path` | Filter results to files under this path (e.g. "src/") | - |
| `-g`, `--filter-glob` | Keep only results whose file path matches this glob (repeatable, OR'd;  e.g. "src/**/*.rs") | - |
| `--no-hash` | Skip BLAKE3 file fingerprinting | - |
| `--follow-symlinks` | Follow symlinks during the scan (off by default for security) | - |
| `--no-index` | Skip the dgrep index statistics section | - |
| path | Repository to report on (default: current directory) | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

### `fila config`

Manage filament configuration (see `docs/FILA-TOML.md`)

| Option | Description | Default |
| ------ | ----------- | ------- |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

#### `fila config init`

Write to a `fila.toml` in the repository. Fills missing keys by default.  Use `--force` to overwrite

| Option | Description | Default |
| ------ | ----------- | ------- |
| path | Repository to initialize. (default: current directory) | - |
| `--force` | Wipes an existing `fila.toml` config and rewrites from defaults | - |

#### `fila config show`

Print the effective configuration with per-key sources

| Option | Description | Default |
| ------ | ----------- | ------- |
| `-p`, `--path` | Repository to show configuration for (default: current directory) | - |
| `-f`, `--format` | Output document format | `text` |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

### `fila model`

List, download, and inspect embedding/reranker models

| Option | Description | Default |
| ------ | ----------- | ------- |
| `-f`, `--format` | Output document format | `text` |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

#### `fila model init`

Download the default embedding model into the filament cache

| Option | Description | Default |
| ------ | ----------- | ------- |
| `--force` | Replace the cached default model with a fresh download | - |

#### `fila model show`

Table of every model with its cache status; -l prints just the cache directory

| Option | Description | Default |
| ------ | ----------- | ------- |
| `-l`, `--locate` | Print the model cache directory only (for scripts and CI) | - |

#### `fila model download`

Download a model into the filament cache (default: the default embedding model)

| Option | Description | Default |
| ------ | ----------- | ------- |
| name | Model short name (see `fila model show`). Leave blank to send default model | - |
<!-- END GENERATED: cli-flags | Auto-generated snippet. Do not edit between markers. -->
