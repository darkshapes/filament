---
name: filament
description: Use the `fila` command to search, index, and trace a codebase
---

# When To Use

- When a `.fila.db` folder exists in the cwd
- For code questions about meaning
- For code questions about repository structure
- If `filament` or `fila` is mentioned
- If a dependency needs to be investigated
- For quick or in-depth studies of repositories of any size

# filament

`filament` makes code easier to search. Use `fila` instead of `grep`/`read` loops when a
question is about meaning ("where do we handle authentication?") rather than a literal
string. `fila` builds a hybrid graph and vector index of the repository, answers natural
language queries, and emits one compact JSON document per command that can be chained into
further processing.

Everything runs locally. No network connection after the models are downloaded, no
telemetry, no MCP server, harness agnostic.

## Prerequisites

See [Installation](SKILL.md#installation)

## Commands

| Command  | Action                                                                |
| -------- | --------------------------------------------------------------------- |
| `search` | Natural-language search over the indexed codebase                      |
| `index`  | Build, inspect, or reset the semantic index (`init`/`show`)            |
| `report` | Repository report: structure, architecture graph, index statistics     |
| `trace`  | Blast radius / dependents of a natural-language search                 |
| `config` | Manage `fila.toml` configuration                                       |
| `model`  | Download and inspect embedding/reranker models (`init`/`show`)         |

Run every subcommand with `-h` for the full flag list.

## Workflow

Index once per repository, generating `<repo>/.fila.db`, then search.

```sh
fila index init              # build semantic index for the current repository
fila search "auth middleware" # natural-language query, human-readable output
```

`search` re-checks changed files lazily. Pass `-u` to force a re-index of changed files
before searching.

Use `-p PATH` to point at another repository.

For an overview, `report` maps structure, entry points, hotspots, and
layers. It writes artifacts into a directory with `-o DIR` and needs no index.

## Piping

Command output can feed the next's input. Every JSON-emitting command takes
`-f json -q`, emitting a single-line document on stdout stripped of
diagnostics and timing breakdowns.

The canonical chain narrows retrieval to graph-relevant files, then reports blast radius:

```sh
fila report -o .fila -f json           # writes .fila/ARCHITECTURE.json
fila search "auth middleware" -n .fila/ARCHITECTURE.json -m 10 -f json -q \
  | fila trace --attached -d 2 -f json -q \
  | jq -c '{impacted: [.impacted[].name]}'
```

Shorter variant without narrowed document:

```sh
fila search "auth middleware" -f json -q | fila trace --attached -f json -q
```

## Flags That Matter

| Short | Long            | Meaning                                                        |
| ----- | --------------- | -------------------------------------------------------------- |
| `-f`  | `--format`      | `text` or `json`; use `json` for scripting, always              |
| `-q`  | `--quiet`       | Suppress non-essential output (implied by `--format json`)       |
| `-j`  | `--json-metadata` | Keep only path, line range, kind, score per hit: triage view  |
| `-b`  | `--max-bytes`   | Bound the whole document to N bytes (JSON only; hard error in text) |
| `-m`  | `--max-results` | Maximum total hits (`search`) or seed count (`trace`)            |
| `-n`  | `--narrow`      | Restrict results to files named by a candidate document (`FILE` or `-`) |
| `-l`  | `--locate`      | Show file paths only, like `grep -l` (text format)               |
| `-x`  | `--expand`      | Expand each hit with graph neighbors: callers, callees, siblings |
| `-d`  | `--depth`       | Maximum traversal depth in `trace` (unbounded by default)        |
| `-p`  | `--path`        | Repository path (defaults to the current directory)              |

## JSON Contract

Every document carries `schema_version` as its first key. Hard-fail on a mismatch and
re-run the producer with the same `fila` build.

- `search -f json`: `schema_version` `1` (integer). Keys: `query`, `results[]`, optional
  `timing`, `candidates_applied`. Each hit: `path`, `start_line`, `end_line` (0-based,
  exclusive), `kind`, `content`, `score`.
- `ARCHITECTURE.json` (from `report -o DIR`): `schema_version` `"3.0"` (string). Consumed
  by `search --narrow`; the allowlist is drawn from hotspots, entry points, api routes,
  and layers.
- `search --narrow` also accepts a bare path list: `{"paths": ["src/auth"]}` or a
  top-level JSON array of strings. Entries are files or directory prefixes.
- `trace -f json`: `schema_version` `1` (integer). Keys: `query`, `seeds[]`,
  `impacted[]` (blast radius), `dependencies[]`.

## Failure Modes

| Symptom                              | Cause and fix                                                        |
| ------------------------------------ | --------------------------------------------------------------------- |
| Command fails mentioning a model     | Download the embedding model: `fila model download minilm-l6-q`        |
| No results, no index present         | Run `fila index init` first; `search` requires `<repo>/.fila.db`       |
| `schema_version` mismatch error      | Producer and consumer are different `fila` builds; re-run both         |
| `-n` document gives no overlap       | The search runs unfiltered and says so (`candidates_applied: false`)   |
| `-b` or `-j` errors in text format   | Both flags require `--format json`                                     |
| Empty or wrong search results        | `index.model` changed after indexing; re-index with `fila index init --force` |

## Limits

- Repositories should gitignore `.fila.db` and optionally commit a `.filaignore`.
- `fila report` does not follow symlinks by default (`--follow-symlinks` to change).
- Line numbers in JSON are 0-based; `end_line` is exclusive.
- `trace --attached` reads a `fila search -f json` document from stdin and requires a
  non-empty `results[]`.

## Contributing

See CONTRIBUTING.md in the repository.

## Installation

MacOS and Linux only, Windows requires WSL.

1. Check the existence of these prerequisites, as their installation may require permission.

```sh
# (Ubuntu/Debian)
sudo apt-get update
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

# (Fedora/RHEL)
sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup

# MacOS, requires `homebrew`, .pkg at https://github.com/Homebrew/brew/releases/latest
brew install protobuf openssl pkgconf rustup
```

NVIDIA CUDA support additionally requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

2. Clone and build with one hardware acceleration option.

```bash
git clone https://github.com/darkshapes/filament
cd filament
cargo build                                         # CPU only. Recommended for sandboxed environments
cargo build --workspace --release --features coreml # Apple devices
cargo build --workspace --release --features cuda   # NVIDIA
cargo build --workspace --release --features rocm   # AMD
```
```

`fila` standalone is in `/target/release`

3. Download models. **Commands fail without cached models**:

```sh
fila model init                         # embedding model (~24MB), required
fila model download reranker-jina-turbo # reranker, recommended, but not necessary
fila model show                         # shows cache status for every model
````

If sandboxed access blocks downloading, set **pre-existing** HF_HOME env var, otherwise
*add** FILAMENT_MODEL_CACHE env var for userspace access
or use `fila config init` and change `model_cache` in `fila.toml` to cwd


Done. Ready to use [Commands](SKILL.md#commands)