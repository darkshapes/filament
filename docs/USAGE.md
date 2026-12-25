---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Command line help instructions
---
 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

> [!CAUTION]
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.

# Usage

## Command Tree

<!-- BEGIN GENERATED: cli-flags | Auto-generated snippet. Do not edit between markers. -->
## `fila`

filament ultralight code analysis

### `fila search`

Search an indexed codebase using natural language. Methodology: Query embedding → Vector search → BM25 search → RRF fusion → (Optional) Reranking

| Option | Description | Default |
| ------ | ----------- | ------- |
| query | Natural-language query (e.g. "where do we handle authentication?") | - |
| `-m`, `--max-results` | Maximum total results (default: `search.max_results` from fila.toml, else 25) | - |
| `--per-file` | Maximum matches shown per file (text format) | `1` |
| `-c`, `--content` | Show full chunk content instead of snippets (text format) | - |
| `--scores` | Include timing breakdown | - |
| `-l`, `--locate` | Show file paths only, like grep -l (text format) | - |
| `-j`, `--json-metadata` | Emit only result metadata: path, line range, kind, score (JSON format) | - |
| `-b`, `--max-bytes` | Bound the emitted JSON document to N bytes (truncate content first, then drop trailing results; JSON format only) | - |
| `-o`, `--vector-only` | Use vector-only search (disable hybrid FTS; default: `search.vector_only`) | - |
| `--rrf-k` | RRF k parameter for score fusion (default: `search.rrf_k` from fila.toml, else 20) | - |
| `-r`, `--rerank` | Enable neural reranking (default: `search.rerank` from fila.toml) | - |
| `-t`, `--rerank-top` | Number of top results to rerank (default: `search.rerank_top` from fila.toml, else 50) | - |
| `--filter-path` | Filter results to files under this path (e.g. "src/") | - |
| `-n`, `--narrow` | Narrow results to files named by a candidate document: `ARCHITECTURE.json` from `fila report -o DIR -f json`, a bare `{"paths": [...]}`, or `-` for stdin | - |
| `-x`, `--expand` | Expand each hit with graph neighbors (callers, callees, siblings) via grahm | - |
| `-e`, `--embedder` | Embedding model override (must match the index's model; default: `index.model` from fila.toml, else the index's own model) | - |
| `-p`, `--path` | Repository to search (defaults to the current directory) | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |
| `-u`, `--update` | Force re-index of changed files before searching | - |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

### `fila index`

Build, inspect, or reset the semantic index for a repository

| Option | Description | Default |
| ------ | ----------- | ------- |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

#### `fila index init`

Index a repository: incremental by default; with an existing index, --force confirms a wipe and full re-index

| Option | Description | Default |
| ------ | ----------- | ------- |
| path | Repository to index (defaults to the current directory) | - |
| `--force` | Wipe an existing index (after confirmation) and re-index from scratch | - |
| `--dry-run` | Report what would be indexed without writing anything | - |
| `-g`, `--global` | Index into the shared global store instead of <repo>/.fila.db | - |
| `-e`, `--embedder` | Embedding model to use | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |

#### `fila index show`

Print index statistics for a repository

| Option | Description | Default |
| ------ | ----------- | ------- |
| path | Repository to show statistics for (defaults to the current directory) | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |

### `fila report`

Repository report: structure, architecture graph, and index statistics

| Option | Description | Default |
| ------ | ----------- | ------- |
| `-o`, `--output` | Directory to write full grahm report artifacts into (creates it if missing) | - |
| `-i`, `--ignore` | Additional directories/files/glob patterns to ignore | - |
| `--no-hash` | Skip BLAKE3 file fingerprinting | - |
| `--follow-symlinks` | Follow symlinks during the scan (off by default for security) | - |
| `--no-index` | Skip the dgrep index statistics section | - |
| repository | Repository to report on (defaults to the current directory) | - |
| `--config` | Path to a specific fila.toml configuration | - |
| `-f`, `--format` | Output document format | `text` |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr | - |
| `-q`, `--quiet` | Suppress non-essential output (always on if `--format json`) | - |

### `fila trace`

Trace blast radius / dependencies using natural-language search

| Option | Description | Default |
| ------ | ----------- | ------- |
| query | Natural-language query whose hits seed the traversal (required unless `--attached`) | - |
| `-m`, `--max-results` | Search results used as seeds (default: `search.max_results` from fila.toml, else 10) | - |
| `-d`, `--depth` | Maximum traversal depth (unbounded by default) | - |
| `-s`, `--seed-entry` | Also seed from detected entry points | - |
| `-a`, `--attached` | Take seeds from a `fila search -f json` document on stdin instead of running a search | - |
| `-p`, `--path` | Repository to search and analyze (defaults to the current directory) | - |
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

Write or complete a `fila.toml` in the repository

| Option | Description | Default |
| ------ | ----------- | ------- |
| path | Repository to initialize (defaults to the current directory) | - |
| `--force` | Fully regenerate an existing `fila.toml` from defaults (without this, init only completes missing keys and keeps existing values) | - |

#### `fila config show`

Print the effective configuration with per-key sources

| Option | Description | Default |
| ------ | ----------- | ------- |
| `--path` | Repository to show configuration for (defaults to the current directory) | - |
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

Table of every model with its cache status

#### `fila model download`

Download a model into the filament cache (default: the default embedding model)

| Option | Description | Default |
| ------ | ----------- | ------- |
| name | Model short name (see `fila model show`); defaults to the default model | - |

#### `fila model path`

Print the model cache directory (for scripts and CI)
<!-- END GENERATED: cli-flags | Auto-generated snippet. Do not edit between markers. -->

Single-letter short arguments are tuned for 'hot-path' piping; structural
options use the spelled-out form. `index`, `config`, and `model` are command
groups: each requires a subcommand; running one bare prints its help. Full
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

<!-- BEGIN GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->
An example chain to narrow retrieval to graph-relevant files, then report blast radius:

```sh
fila report -o .fila -f json
fila search "auth middleware" -n .fila/ARCHITECTURE.json -m 10 -f json -q \
  | fila trace --attached -d 2 -f json -q \
  | jq -c '{impacted: [.impacted[].name]}'
```

Shorter variants:

```sh
# search into trace, no candidate document
fila search "auth middleware" -f json -q | fila trace --attached -f json -q

# candidate document from stdin
jq -c '{paths: ["src/auth", "src/middleware"]}' \
  | fila search "token validation" -n - -f json -q
```

## `jq` Recipes

```sh
# paths only, best hit first
fila search "auth middleware" -f json -q | jq -r '.results[].path'

# path and line range per hit (equivalent to -j)
fila search "auth" -j -f json -q \
  | jq -r '.results[] | "\(.path):\(.start_line)-\(.end_line)"'

# names of everything the seeds impact
fila trace --attached -f json -q | jq -r '.impacted[].name'

# impacted nodes grouped by file
fila trace --attached -f json -q \
  | jq -r '.impacted | group_by(.path)[] | "\(.[0].path): \(length)"'

# candidate allowlist from hotspots, piped straight into search
fila report -o .fila -f json -q
jq '{paths: [.hotspots[].file_path]}' .fila/ARCHITECTURE.json \
  | fila search "auth" -n - -f json -q
```
<!-- END GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->
