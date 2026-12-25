---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Explicit CLI schema for the fila command tree
---

# CLI Schema

The explicit command tree of the `fila` binary. Every command group takes a required subcommand.
Running a group without arguments prints its help (code 2 exit).

<!-- BEGIN GENERATED: cli-flags -->

## `fila`

filament ultralight code analysis

### `fila search`

Search an indexed codebase using natural language. Methodology: Query embedding → Vector search → BM25 search → RRF fusion → (Optional) Reranking

| Option                  | Description                                                                                                                                               | Default |
| ----------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| query                   | Natural-language query (e.g. "where do we handle authentication?")                                                                                        | -       |
| `-m`, `--max-results`   | Maximum total results (default: `search.max_results` from fila.toml, else 25)                                                                             | -       |
| `--per-file`            | Maximum matches shown per file (text format)                                                                                                              | `1`     |
| `-c`, `--content`       | Show full chunk content instead of snippets (text format)                                                                                                 | -       |
| `--scores`              | Include timing breakdown                                                                                                                                  | -       |
| `-l`, `--locate`        | Show file paths only, like grep -l (text format)                                                                                                          | -       |
| `-j`, `--json-metadata` | Emit only result metadata: path, line range, kind, score (JSON format)                                                                                    | -       |
| `-b`, `--max-bytes`     | Bound the emitted JSON document to N bytes (truncate content first, then drop trailing results; JSON format only)                                         | -       |
| `-o`, `--vector-only`   | Use vector-only search (disable hybrid FTS; default: `search.vector_only`)                                                                                | -       |
| `--rrf-k`               | RRF k parameter for score fusion (default: `search.rrf_k` from fila.toml, else 20)                                                                        | -       |
| `-r`, `--rerank`        | Enable neural reranking (default: `search.rerank` from fila.toml)                                                                                         | -       |
| `-t`, `--rerank-top`    | Number of top results to rerank (default: `search.rerank_top` from fila.toml, else 50)                                                                    | -       |
| `--filter-path`         | Filter results to files under this path (e.g. "src/")                                                                                                     | -       |
| `-n`, `--narrow`        | Narrow results to files named by a candidate document: `ARCHITECTURE.json` from `fila report -o DIR -f json`, a bare `{"paths": [...]}`, or `-` for stdin | -       |
| `-x`, `--expand`        | Expand each hit with graph neighbors (callers, callees, siblings) via grahm                                                                               | -       |
| `-e`, `--embedder`      | Embedding model override (must match the index's model; default: `index.model` from fila.toml, else the index's own model)                                | -       |
| `-p`, `--path`          | Repository to search (defaults to the current directory)                                                                                                  | -       |
| `--config`              | Path to a specific fila.toml configuration                                                                                                                | -       |
| `-f`, `--format`        | Output document format                                                                                                                                    | `text`  |
| `-u`, `--update`        | Force re-index of changed files before searching                                                                                                          | -       |
| `-v`, `--verbose`       | Verbose diagnostic logging on stderr                                                                                                                      | -       |
| `-q`, `--quiet`         | Suppress non-essential output (always on if `--format json`)                                                                                              | -       |

### `fila index`

Build, inspect, or reset the semantic index for a repository

| Option            | Description                                                  | Default |
| ----------------- | ------------------------------------------------------------ | ------- |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr                         | -       |
| `-q`, `--quiet`   | Suppress non-essential output (always on if `--format json`) | -       |

#### `fila index init`

Index a repository: incremental by default; with an existing index, --force confirms a wipe and full re-index

| Option             | Description                                                           | Default |
| ------------------ | --------------------------------------------------------------------- | ------- |
| path               | Repository to index (defaults to the current directory)               | -       |
| `--force`          | Wipe an existing index (after confirmation) and re-index from scratch | -       |
| `--dry-run`        | Report what would be indexed without writing anything                 | -       |
| `-g`, `--global`   | Index into the shared global store instead of <repo>/.fila.db         | -       |
| `-e`, `--embedder` | Embedding model to use                                                | -       |
| `--config`         | Path to a specific fila.toml configuration                            | -       |
| `-f`, `--format`   | Output document format                                                | `text`  |

#### `fila index show`

Print index statistics for a repository

| Option           | Description                                                           | Default |
| ---------------- | --------------------------------------------------------------------- | ------- |
| path             | Repository to show statistics for (defaults to the current directory) | -       |
| `--config`       | Path to a specific fila.toml configuration                            | -       |
| `-f`, `--format` | Output document format                                                | `text`  |

### `fila report`

Repository report: structure, architecture graph, and index statistics

| Option              | Description                                                                 | Default |
| ------------------- | --------------------------------------------------------------------------- | ------- |
| `-o`, `--output`    | Directory to write full grahm report artifacts into (creates it if missing) | -       |
| `-i`, `--ignore`    | Additional directories/files/glob patterns to ignore                        | -       |
| `--no-hash`         | Skip BLAKE3 file fingerprinting                                             | -       |
| `--follow-symlinks` | Follow symlinks during the scan (off by default for security)               | -       |
| `--no-index`        | Skip the dgrep index statistics section                                     | -       |
| repository          | Repository to report on (defaults to the current directory)                 | -       |
| `--config`          | Path to a specific fila.toml configuration                                  | -       |
| `-f`, `--format`    | Output document format                                                      | `text`  |
| `-v`, `--verbose`   | Verbose diagnostic logging on stderr                                        | -       |
| `-q`, `--quiet`     | Suppress non-essential output (always on if `--format json`)                | -       |

### `fila trace`

Trace blast radius / dependencies using natural-language search

| Option                | Description                                                                           | Default |
| --------------------- | ------------------------------------------------------------------------------------- | ------- |
| query                 | Natural-language query whose hits seed the traversal (required unless `--attached`)   | -       |
| `-m`, `--max-results` | Search results used as seeds (default: `search.max_results` from fila.toml, else 10)  | -       |
| `-d`, `--depth`       | Maximum traversal depth (unbounded by default)                                        | -       |
| `-s`, `--seed-entry`  | Also seed from detected entry points                                                  | -       |
| `-a`, `--attached`    | Take seeds from a `fila search -f json` document on stdin instead of running a search | -       |
| `-p`, `--path`        | Repository to search and analyze (defaults to the current directory)                  | -       |
| `--config`            | Path to a specific fila.toml configuration                                            | -       |
| `-f`, `--format`      | Output document format                                                                | `text`  |
| `-v`, `--verbose`     | Verbose diagnostic logging on stderr                                                  | -       |
| `-q`, `--quiet`       | Suppress non-essential output (always on if `--format json`)                          | -       |

### `fila config`

Manage filament configuration (see `docs/FILA-TOML.md`)

| Option            | Description                                                  | Default |
| ----------------- | ------------------------------------------------------------ | ------- |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr                         | -       |
| `-q`, `--quiet`   | Suppress non-essential output (always on if `--format json`) | -       |

#### `fila config init`

Write or complete a `fila.toml` in the repository

| Option    | Description                                                                                                                       | Default |
| --------- | --------------------------------------------------------------------------------------------------------------------------------- | ------- |
| path      | Repository to initialize (defaults to the current directory)                                                                      | -       |
| `--force` | Fully regenerate an existing `fila.toml` from defaults (without this, init only completes missing keys and keeps existing values) | -       |

#### `fila config show`

Print the effective configuration with per-key sources

| Option            | Description                                                              | Default |
| ----------------- | ------------------------------------------------------------------------ | ------- |
| `--path`          | Repository to show configuration for (defaults to the current directory) | -       |
| `-f`, `--format`  | Output document format                                                   | `text`  |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr                                     | -       |
| `-q`, `--quiet`   | Suppress non-essential output (always on if `--format json`)             | -       |

### `fila model`

List, download, and inspect embedding/reranker models

| Option            | Description                                                  | Default |
| ----------------- | ------------------------------------------------------------ | ------- |
| `-f`, `--format`  | Output document format                                       | `text`  |
| `-v`, `--verbose` | Verbose diagnostic logging on stderr                         | -       |
| `-q`, `--quiet`   | Suppress non-essential output (always on if `--format json`) | -       |

#### `fila model init`

Download the default embedding model into the filament cache

| Option    | Description                                            | Default |
| --------- | ------------------------------------------------------ | ------- |
| `--force` | Replace the cached default model with a fresh download | -       |

#### `fila model show`

Table of every model with its cache status

#### `fila model download`

Download a model into the filament cache (default: the default embedding model)

| Option | Description                                                             | Default |
| ------ | ----------------------------------------------------------------------- | ------- |
| name   | Model short name (see `fila model show`); defaults to the default model | -       |

#### `fila model path`

Print the model cache directory (for scripts and CI)

<!-- END GENERATED: cli-flags -->

JSON documents always carry `schema_version` as their first key; a mismatch
between producer and consumer is a hard error. See
[PIPES.md](PIPES.md) for the JSON contracts and chaining recipes.

## `fila search`

```
fila search [OPTIONS] <QUERY>
```

JSON: `schema_version` 1. Keys: `query`, `results[]`, optional `timing`,
`candidates_applied`.

## `fila index`

```
fila index <COMMAND>
```

| Subcommand | Action                                     |
| ---------- | ------------------------------------------ |
| `init`     | Index a repository; incremental by default |
| `show`     | Print index statistics                     |

### `fila index init [PATH]`

Semantics:

- No existing index: incremental index (fills in what is missing).
- Existing index, no `--force`: hard error pointing at `--force`.
- Existing index, `--force`: y/N confirmation on a terminal, then wipe and
  full re-index. Non-interactive runs (piped stdin or non-TTY stdout) refuse
  instead of blocking or polluting machine-readable output.

JSON: `schema_version` 1. Keys pinned by the contract test: `database_path`,
`model`, `dimensions`, `dry_run`, `incremental`, `files_discovered`,
`files_indexed`, `files_unchanged`, `files_deleted`, `chunks_created`,
`chunks_in_store`, `fts_documents`, `store_bytes`, optional `chunks_enriched`.

### `fila index show [PATH]`

JSON: `schema_version` 1. Keys: `index` object with `database_path`, `chunks`,
`files`, `indexed`, `dimensions`, `bytes` (the same shape `fila report -f
json` embeds).

## `fila report`

```
fila report [OPTIONS] [REPOSITORY]
```

JSON: `schema_version` 1. Keys: `summary`, `index` (nullable).
`ARCHITECTURE.json` written with `-o`: `schema_version` "3.0" (string).

## `fila trace`

```
fila trace [OPTIONS] [QUERY]
```

JSON: `schema_version` 1. Keys: `query`, `seeds[]`, `impacted[]`,
`dependencies[]`.

## `fila config`

```
fila config <COMMAND>
```

| Subcommand | Action                                                 |
| ---------- | ------------------------------------------------------ |
| `init`     | Write or complete a `fila.toml` (see FILA-TOML.md)     |
| `show`     | Print the effective configuration with per-key sources |

### `fila config init [PATH]`

### `fila config show`

JSON: `schema_version` 1. Keys pinned by the contract test (config + sources).

## `fila model`

```
fila model <COMMAND>
```

| Subcommand | Action                                                        |
| ---------- | ------------------------------------------------------------- |
| `init`     | Download the default embedding model into the filament cache  |
| `show`     | Table of every model with its cache status                    |
| `download` | Download a named model (default: the default embedding model) |
| `path`     | Print the model cache directory                               |

### `fila model init`

### `fila model show`

JSON: `schema_version` 1. Keys pinned by the contract test: `cache_dir`,
`offline`, `models[]` (each: `name`, `repo`, `kind`, `dimensions`,
`quantized`, `cached`, `bytes`).

### `fila model download [NAME]`

JSON: `schema_version` 1. Keys pinned by the contract test: `model`,
`cache_dir`, `bytes`.

### `fila model path`

Prints the cache directory path; no JSON.

## Failure contract

- Missing model: `fila model init` (or `fila model download <name>`).
- Missing index: `fila index init`.
- `schema_version` mismatch: producer and consumer are different `fila`
  builds; re-run both.
- Destructive operations (`index init --force`, `config init --force`) require
  the explicit flag; `index init --force` additionally confirms on a terminal.
