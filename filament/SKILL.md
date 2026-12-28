---
name: filament
description: Use the `fila` command to search, index, and trace a codebase
---
 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

# When To Use

- `filament` or `fila` are mentioned
- `.fila.db` folder exists in the cwd
- instead of'grep' or 'sed'
- a dependency needs to be investigated
- a function or method call needs to be traced
- code questions about meaning
- code questions about repository structure
- a study of a repository is required


# Filament

`filament` makes code easier to search. Use `fila` instead of `grep`/`read` loops when a
question is about meaning ("where do we handle authentication?") rather than a literal
string. `fila` builds a hybrid graph and vector index of the repository, answers natural
language queries, and emits one compact JSON document per command that can be chained into
further processing.

Everything runs locally. No network connection after the models are downloaded, no
telemetry, no MCP server, harness agnostic.

## Installation

<!-- BEGIN GENERATED: install | Auto-generated snippet. Do not edit between markers. -->
`filament` supports MacOS and Linux. Windows users should use Windows Subsystem for Linux.

```sh
# Prerequisites (Ubuntu/Debian)
sudo apt-get update
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

# Prerequisites (Fedora/RHEL)
sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup

# Linux NVIDIA CUDA support requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

# Prerequisites (MacOS), requires `xcode-select --install` and `homebrew`, .pkg at https://github.com/Homebrew/brew/releases/latest or https://brew.sh
brew install protobuf openssl pkgconf rustup
```

```
git clone https://github.com/darkshapes/filament
cd filament
cargo install just
just install        # `fila` standalone app will be in `~/.local/bin`
fila model init     # Download embedding model for vector search to `~/.cache/huggingface/hub`
```

```sh
just build                                          # CPU only
cargo build --workspace --release --features coreml # Apple hardware acceleration
cargo build --workspace --release --features cuda   # NVIDIA hardware acceleration
cargo build --workspace --release --features rocm   # AMD hardware acceleration

fila model init                         # Download the default model (~24MB https://hf.co/Xenova/all-MiniLM-L6-v2)
fila model download minilm-l6-q         # Specify any model from `fila model show`
fila model download reranker-jina-turbo # Optional reranking model (~150MB https://hf.co/jinaai/jina-reranker-v1-turbo-en)
```

> [!NOTE]
> Repositories scanned by `filament` should gitignore `.fila.db` files and, optionally, commit a `.filaignore` with extra exclusion patterns.

More information at [CONFIG.md](../docs/CONFIG.md) and [FILA-TOML.md](../docs/FILA-TOML.md)
<!-- END GENERATED: install | Auto-generated snippet. Do not edit between markers. -->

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

See [CLI](#cli) for more information.

## Workflow

Index once per repository, generating `<repo>/.fila.db`, then search.

```sh
fila index init               # build semantic index for the current repository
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

<!-- BEGIN GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->
## Advanced Chaining

- `search` output can feed `trace --attached`
- a `report` candidate document narrows `search` with `-n`

`trace --interactive` (`-i`) browses the same results in a ratatui accordion —
one collapsible section per traversal depth, collapsed by default past 20 entries
instead of truncated. It needs a terminal and conflicts with `-f`.

automated runs can generate compact documents with no diagnostics

- `-f json -q` or `-j` for metadata-only hits
- `-b N` to bound document size

An example chain to narrow retrieval to graph-relevant files, then report blast radius:

```sh
fila report -o .fila -f json
fila search "auth middleware" -n .fila/ARCHITECTURE.json -m 10 -f json -q \
  | fila trace --attached -d 2 -f json -q \
  | jq -c '{required_by: [.required_by[].name]}'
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

# names of everything that requires the seeds
fila trace --attached -f json -q | jq -r '.required_by[].name'

# nodes that require the seeds, grouped by file
fila trace --attached -f json -q \
  | jq -r '.required_by | group_by(.path)[] | "\(.[0].path): \(length)"'

# candidate allowlist from hotspots, piped straight into search
fila report -o .fila -f json -q
jq '{paths: [.hotspots[].file_path]}' .fila/ARCHITECTURE.json \
  | fila search "auth" -n - -f json -q
```
<!-- END GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->

## Flags That Matter

| Short | Long            | Meaning                                                        |
| ----- | --------------- | -------------------------------------------------------------- |
| `-f`  | `--format`      | `text` or `json`; use `json` for scripting, always              |
| `-q`  | `--quiet`        |  Suppress non-essential output (implied by `--format json`)       |
| `-j`  | `--json-metadata`| Keep only path, line range, kind, score per hit: triage view  |
| `-b`  | `--max-bytes`   | Bound the whole document to N bytes (JSON only; hard error in text) |
| `-m`  | `--max-results` | Maximum total hits (`search`) or seed count (`trace`)            |
| `-n`  | `--narrow`      | Restrict results to files named by a candidate document (`FILE` or `-`) |
| `-l`  | `--locate`      | Show file paths only, like `grep -l` (text format)               |
| `-x`  | `--expand`      | Expand each hit with graph neighbors: callers, callees, siblings |
| `-d`  | `--depth`       | Maximum traversal depth in `trace` (unbounded by default)        |
| `-p`  | `--path`        | Repository path (defaults to the current directory)              |

## JSON Contract

<!-- BEGIN GENERATED: json-contract | Auto-generated snippet. Do not edit between markers. -->
Every JSON document carries `schema_version` as its first key. Consumers hard-fail
on a mismatch, naming both versions; re-run the producer with the same `fila`
build.

### `search -f json`

Consumed by `trace --attached` and by `jq`. Schema version `2` (integer).

| Key                  | Type   | Meaning                                                        |
| -------------------- | ------ | -------------------------------------------------------------- |
| `schema_version`     | int    | Always `2`                                                      |
| `query`              | string | The query that produced the results                             |
| `results`            | array  | Hits, sorted by score descending                                |
| `timing`             | object | Present only with `--scores`; otherwise `null`                  |
| `candidates_applied` | bool   | Present only with `-n`; `false` means the search ran unfiltered |

Each `results[]` entry: `path`, `start_line`, `end_line`, `kind`, `content`,
`score`, plus `signature`, `context_prev`, `context_next` when the index carries
them. Line numbers are 0-based and `end_line` is exclusive. `trace --attached`
requires `query`, `results` (non-empty), and `schema_version`; the rest is ignored.

### `ARCHITECTURE.json` (from `report -o DIR -f json`)

Consumed by `search --narrow`. Schema version `"3.0"` (string). The
allowlist is drawn from `hotspots[].file_path`, `entry_points[].file_path`,
`api_routes[].file_path`, and `layers[].directory_paths` (directory prefixes). An
empty allowlist is an error, not a silent pass-through.

### `search --narrow` also accepts bare path lists

```json
{ "paths": ["src/auth", "src/main.rs"] }
```

or a top-level JSON array of strings. Entries are files or directory prefixes,
relative to the repository root; a hit matches an entry when it is the entry or
sits under it. Build these with `jq` from any source.

### `trace -f json`

Terminal stage; no consumer requires it. Schema version `2` (integer).

| Key          | Type  | Meaning                                            |
| ------------ | ----- | -------------------------------------------------- |
| `query`      | string | The seed query                                     |
| `seeds`      | array | Seeds resolved to graph nodes, with `total_impacted` |
| `required_by` | array | Dependents (blast radius), union across all seeds  |
| `depends_on` | array | Nodes reachable via dependency edges             |

Each node: `node_id`, `name`, `kind`, `path`, `depth` (edges from the nearest seed), `via` (sorted edge kinds that reached the node; empty for seeds).

`trace` also takes `--via KINDS`, a comma-separated allowlist of edge kinds the
traversal follows (default: all but `contains`). It is a traversal filter, not an
output filter: an excluded kind is never followed, so a node reachable by both a
`calls` and an `imports` edge survives `--via imports`. `contains` is rejected
because containment is never a dependency. Valid kinds:

- `imports` — file imports file
- `calls` — function calls function
- `routes_to` — API route dispatches to handler
- `inherits_from` — class extends/implements base
- `depends_on` — general architectural dependency (no producer yet; accepted for round-trip)

## Failure Contract

For scripted use, run every JSON-emitting command as:

```sh
fila search "<query>" -f json -q
```

- `-f json -q` emits exactly one compact document on stdout, one line, no
  diagnostics, no timing breakdown unless `--scores` is given.
- `-j` / `--json-metadata` keeps only `path`, `start_line`, `end_line`, `kind`,
  `score` per result: the triage view before spending context on content.
- `-b N` / `--max-bytes N` bounds the whole document to `N` bytes: content is
  halved first, then trailing (weakest) results are dropped. What was cut appears
  in a `truncated: {content, results}` key only when something actually was; an
  unbounded or already-fitting document is byte-identical to the plain one.
- `-b` and `-j` are hard errors in text format.
- `-n` preflights the allowlist against the index: zero overlap means the search
  runs unfiltered and the document says so (`candidates_applied: false`) rather
  than failing or silently narrowing.
- Missing model: `fila model init` (or `fila model download <name>`).
- Missing index: `fila index init`.
- Destructive operations (`index init --force`, `config init --force`) require
  confirmation.

Flag convention: single-letter shorts are hot-path tuning (`-m`, `-q`, `-b`,
`-j`, `-n`, `-a`); structural options stay spelled out (`--narrow`,
`--attached`, `--max-bytes`). Model overrides use `-e` / `--embedder`
(`-c` means `--content` on `search`).
<!-- END GENERATED: json-contract | Auto-generated snippet. Do not edit between markers. -->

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

Done. Ready to use [Commands](#commands)

## CLI Flags

<!-- BEGIN GENERATED: cli-flags | Auto-generated snippet. Do not edit between markers. -->
## `fila`

filament ultralight code analysis

### `fila search`

Search an indexed codebase using natural language. Vector → BM25 → RRF Fusion → (Optional) Reranking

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
| `--via` | Comma-separated edge kinds to traverse (default: all but `contains`)  Valid kinds: imports — file imports file calls — function calls function routes_to — API route dispatches to handler inherits_from — class extends/implements base depends_on — general architectural dependency | - |
| `-a`, `--attached` | Take seeds from a `fila search -f json` document on stdin instead of running a search | - |
| `-i`, `--interactive` | Browse results interactively in a ratatui accordion (requires a terminal) | - |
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
