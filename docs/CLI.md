---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Explicit CLI schema for the fila command tree
---

# CLI Schema

The explicit command tree of the `fila` binary. Every command group
(`config`, `index`, `model`) takes a required subcommand; running a group bare
prints its help and exits with code 2.

Global output flags (every command):

| Flag                | Meaning                                          |
| ------------------- | ------------------------------------------------ |
| `-f, --format`      | `text` or `json` (json implies quiet)            |
| `-v, --verbose`     | Verbose diagnostic logging on stderr             |
| `-q, --quiet`       | Suppress non-essential output                    |

JSON documents always carry `schema_version` as their first key; a mismatch
between producer and consumer is a hard error. See
[PIPES.md](PIPES.md) for the JSON contracts and chaining recipes.

## `fila search`

```
fila search [OPTIONS] <QUERY>
```

| Flag                       | Meaning                                              |
| -------------------------- | ---------------------------------------------------- |
| `-m, --max-results <N>`    | Maximum total results                               |
| `--per-file <N>`           | Maximum matches shown per file (text)               |
| `-c, --content`            | Full chunk content instead of snippets (text)       |
| `--scores`                 | Include timing breakdown                            |
| `-l, --locate`             | File paths only, like `grep -l` (text)              |
| `-j, --json-metadata`      | Metadata-only hits (json)                           |
| `-b, --max-bytes <N>`      | Bound the JSON document to N bytes (json)           |
| `-o, --vector-only`        | Vector-only search (disable hybrid FTS)             |
| `--rrf-k <K>`              | RRF k parameter for score fusion                    |
| `-r, --rerank`             | Enable neural reranking                             |
| `-t, --rerank-top <N>`     | Number of top results to rerank                     |
| `--filter-path <PATH>`     | Filter results to files under this path             |
| `-n, --narrow <FILE\|->`   | Narrow to files named by a candidate document       |
| `-x, --expand`             | Expand hits with graph neighbors                    |
| `-e, --embedder <MODEL>`   | Embedding model override                            |
| `-p, --path <PATH>`        | Repository to search                                |
| `--config <FILE>`          | Path to a specific fila.toml                        |
| `-u, --update`             | Force re-index of changed files before searching    |

JSON: `schema_version` 1. Keys: `query`, `results[]`, optional `timing`,
`candidates_applied`.

## `fila index`

```
fila index <COMMAND>
```

| Subcommand | Action                                                                  |
| ---------- | ----------------------------------------------------------------------- |
| `init`     | Index a repository; incremental by default                              |
| `show`     | Print index statistics                                                   |

### `fila index init [PATH]`

| Flag                 | Meaning                                                        |
| -------------------- | -------------------------------------------------------------- |
| `--force`            | Wipe an existing index (after y/N confirmation) and re-index   |
| `--dry-run`          | Report what would be indexed without writing anything          |
| `-g, --global`       | Index into the shared global store instead of `<repo>/.fila.db`|
| `-e, --embedder <M>` | Embedding model to use                                         |
| `--config <FILE>`    | Path to a specific fila.toml                                   |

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

| Flag              | Meaning                          |
| ----------------- | -------------------------------- |
| `--config <FILE>` | Path to a specific fila.toml     |

JSON: `schema_version` 1. Keys: `index` object with `database_path`, `chunks`,
`files`, `indexed`, `dimensions`, `bytes` (the same shape `fila report -f
json` embeds).

## `fila report`

```
fila report [OPTIONS] [REPOSITORY]
```

| Flag                 | Meaning                                            |
| -------------------- | -------------------------------------------------- |
| `-o, --output <DIR>` | Write full grahm report artifacts into DIR         |
| `-i, --ignore <P>`   | Additional ignore patterns (repeatable)            |
| `--no-hash`          | Skip BLAKE3 file fingerprinting                    |
| `--follow-symlinks`  | Follow symlinks during the scan                    |
| `--no-index`         | Skip the dgrep index statistics section            |
| `--config <FILE>`    | Path to a specific fila.toml                       |

JSON: `schema_version` 1. Keys: `summary`, `index` (nullable).
`ARCHITECTURE.json` written with `-o`: `schema_version` "3.0" (string).

## `fila trace`

```
fila trace [OPTIONS] [QUERY]
```

| Flag                    | Meaning                                              |
| ----------------------- | ---------------------------------------------------- |
| `-m, --max-results <N>` | Seed count from the search                           |
| `-d, --depth <N>`       | Maximum traversal depth (unbounded by default)       |
| `-s, --seed-entry`      | Also seed from detected entry points                 |
| `-a, --attached`        | Seeds from a `fila search -f json` document on stdin |
| `-p, --path <PATH>`     | Repository to search and analyze                     |
| `--config <FILE>`       | Path to a specific fila.toml                         |

JSON: `schema_version` 1. Keys: `query`, `seeds[]`, `impacted[]`,
`dependencies[]`.

## `fila config`

```
fila config <COMMAND>
```

| Subcommand   | Action                                                  |
| ------------ | ------------------------------------------------------- |
| `init`       | Write or complete a `fila.toml` (see FILA-TOML.md)      |
| `show`       | Print the effective configuration with per-key sources  |

### `fila config init [PATH]`

| Flag      | Meaning                                                              |
| --------- | -------------------------------------------------------------------- |
| `--force` | Fully regenerate an existing `fila.toml` from defaults               |

### `fila config show`

| Flag              | Meaning                                  |
| ----------------- | ---------------------------------------- |
| `--path <PATH>`   | Repository to show configuration for     |

JSON: `schema_version` 1. Keys pinned by the contract test (config + sources).

## `fila model`

```
fila model <COMMAND>
```

| Subcommand       | Action                                                        |
| ---------------- | ------------------------------------------------------------- |
| `init`           | Download the default embedding model into the filament cache  |
| `show`           | Table of every model with its cache status                    |
| `download`       | Download a named model (default: the default embedding model) |
| `path`           | Print the model cache directory                               |

### `fila model init`

| Flag      | Meaning                                                  |
| --------- | -------------------------------------------------------- |
| `--force` | Replace the cached default model with a fresh download   |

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