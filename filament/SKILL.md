---
name: filament
description: Use the `fila` command to search, index, and trace a codebase
---
> [!CAUTION]
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.

# When To Use

- `filament` or `fila` are mentioned
- `.fila.db` folder exists in the cwd
- a dependency needs to be investigated
- a function or method call needs to be traced
- code questions about meaning
- code questions about repository structure
- a study of a repository is required

# filament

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

1. Check the existence of these prerequisites. Note their installation may require permission.

```sh
# (Ubuntu/Debian)
sudo apt-get update
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

# (Fedora/RHEL)
sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup

# MacOS, requires `xcode-select --install` and `homebrew`, .pkg at https://github.com/Homebrew/brew/releases/latest or https://brew.sh
brew install protobuf openssl pkgconf rustup
```

NVIDIA CUDA support additionally requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

2. Clone and build with one hardware acceleration option.

```sh
git clone https://github.com/darkshapes/filament
cd filament
cargo build                                         # CPU only. Recommended for sandboxed environments
cargo build --workspace --release --features coreml # Apple
cargo build --workspace --release --features cuda   # NVIDIA
cargo build --workspace --release --features rocm   # AMD
```

`fila` standalone app will be in `/target/release`

3. Download the embedding model (~24MB). **Commands fail without cached models**:

```sh
fila model init                   # download the default model
fila model download minilm-l6-q   # specify any model from `fila model show`
```

Optionally, download the reranking model (~150MB):

```sh
fila model download reranker-jina-turbo # default
```

**Only `fila model init` and `fila model download` connect online.** Commands will fail if models are not downloaded.

Though its faster and more reliable to use `fila model`, the model repositories can also be found here:

- [Xenova/all-MiniLM-L6-v2](https://huggingface.co/Xenova/all-MiniLM-L6-v2)
- [jinaai/jina-reranker-v1-turbo-en](https://huggingface.co/jinaai/jina-reranker-v1-turbo-en)

Default download location is `~/.cache/huggingface/hub`. See [CONFIG.md](../docs/CONFIG.md) for the necessary environment variables.

> [!NOTE]
> Repositories scanned by `filament` should gitignore `.fila.db` files and, optionally, commit a `.filaignore` with extra exclusion patterns.

See [CONFIG.md#Storage Defaults](../docs/CONFIG.md#Storage%20Defaults) for expected model location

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

See [CLI.md](../docs/CLI.md) for more information.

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

Consumed by `trace --attached` and by `jq`. Schema version `1` (integer).

| Key                  | Type   | Meaning                                                        |
| -------------------- | ------ | -------------------------------------------------------------- |
| `schema_version`     | int    | Always `1`                                                      |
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

Terminal stage; no consumer requires it. Schema version `1` (integer).

| Key          | Type  | Meaning                                            |
| ------------ | ----- | -------------------------------------------------- |
| `query`      | string | The seed query                                     |
| `seeds`      | array | Seeds resolved to graph nodes, with `total_impacted` |
| `impacted`   | array | Dependents (blast radius), union across all seeds  |
| `dependencies` | array | Nodes reachable via dependency edges             |

Each node: `node_id`, `name`, `kind`, `path`, `depth` (edges from the nearest seed).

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
