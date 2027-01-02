---
name: filament
description: Use the `fila` command to search, index, and analyze a codebase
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
language queries, and outputs one compact JSON document per command that can be chained into
further processing.

Bring your own model, or models can be downloaded (NOT automatic or during search). Everything runs locally. No
telemetry, no MCP server, harness agnostic.

## Installation

<!-- BEGIN GENERATED: install | Auto-generated snippet. Do not edit between markers. -->
`filament` supports MacOS and Linux. Windows users should use Windows Subsystem for Linux.

```sh
sudo apt-get update # Prerequisites (Ubuntu/Debian)
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup   # Prerequisites (Fedora/RHEL)

# Linux NVIDIA CUDA support requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

brew install protobuf openssl pkgconf rustup # Prerequisites (MacOS), `xcode-select --install`,  `homebrew` at https://brew.sh

git clone https://github.com/darkshapes/filament
cd filament
cargo install just
just install        # `fila` standalone app will be in `~/.local/bin`
fila model init     # Download embedding model for vector search to `~/.cache/huggingface/hub`

just build                                          # CPU only, Apple
cargo build --workspace --release --features cuda   # NVIDIA hardware acceleration
cargo build --workspace --release --features rocm   # AMD hardware acceleration
cargo build --workspace --release --features coreml # Alternative hardware acceleration

fila model init                         # Download the default model (~24MB https://hf.co/Xenova/all-MiniLM-L6-v2)
fila model download minilm-l6-q         # Specify any model from `fila model show`
fila model download reranker-jina-turbo # Optional reranking model (~150MB https://hf.co/jinaai/jina-reranker-v1-turbo-en)
```

> [!NOTE]
> Repositories scanned by `filament` should gitignore `.fila.db` files and, optionally, commit a `.filaignore` with extra exclusion patterns.
<!-- END GENERATED: install | Auto-generated snippet. Do not edit between markers. -->


```sh
fila index init                  # build semantic index for the current repository
fila search "auth middleware"    # natural-language query, human-readable output
fila search "auth middleware" -u # re-index changed files before searching
fila report -o ./reports         # maps structure, entry points, hotspots, and layers. can be written to directory. does not require index or model

## Piping

Command output can feed the next's input. Every JSON-emitting command takes
`-f json -q`, emitting a single-line document on stdout stripped of
diagnostics and timing breakdowns.

<!-- BEGIN GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->
## Advanced Chaining

- `search --blast` analyzes the hits it just found: one command, no pipe
- a `report` candidate document narrows `search` with `-n`

automated runs can generate compact documents with no diagnostics

- `-f json -q` or `-j` for metadata-only hits
- `-b N` to bound document size

An example chain to narrow retrieval to graph-relevant files, then report blast radius:

```sh
fila report -o .fila -f json
fila search "auth middleware" -n .fila/ARCHITECTURE.json -m 10 --blast -d 2 -f json -q \
  | jq -c '{required_by: [.required_by[].name]}'
```

Shorter variants:

```sh
# blast radius of the top hits, no candidate document
fila search "auth middleware" --blast -f json -q

# candidate document from stdin
jq -c '{paths: ["src/auth", "src/middleware"]}' \
  | fila search "token validation" -n - -f json -q
```

`search --graph-only` skips retrieval entirely: the query is a bare symbol name,
matched exactly against the symbol index. No index, no model, no embeddings —
the document is the same `--blast` shape with an empty `results` array:

```sh
# who requires AuthService, no vector store in sight
fila search AuthService --graph-only --blast -d 2 -f json -q \
  | jq -r '.required_by[].name'

# the same traversal through jq: names of everything it depends on
fila search AuthService --graph-only --blast -f json -q \
  | jq -c '{depends_on: [.depends_on[].name]}'
```

## `jq` Recipes

```sh
# paths only, best hit first
fila search "auth middleware" -f json -q | jq -r '.results[].path'

# path and line range per hit (equivalent to -j)
fila search "auth" -j -f json -q \
  | jq -r '.results[] | "\(.path):\(.start_line)-\(.end_line)"'

# names of everything that requires the seeds
fila search "auth" --blast -f json -q | jq -r '.required_by[].name'

# nodes that require the seeds, grouped by file
fila search "auth" --blast -f json -q \
  | jq -r '.required_by | group_by(.path)[] | "\(.[0].path): \(length)"'

# candidate allowlist from hotspots, piped straight into search
fila report -o .fila -f json -q
jq '{paths: [.hotspots[].file_path]}' .fila/ARCHITECTURE.json \
  | fila search "auth" -n - -f json -q
```
<!-- END GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->

## Commands

| Command  | Action                                                                |
| -------- | --------------------------------------------------------------------- |
| `search` | Natural-language search; `--blast` adds dependents and dependencies   |
| `index`  | Build, inspect, or reset the semantic index (`init`/`show`)            |
| `report` | Repository report: structure, architecture graph, index statistics     |
| `config` | Manage `fila.toml` configuration                                       |
| `model`  | Download and inspect embedding/reranker models (`init`/`show`)         |

Run every subcommand with `-h` for the full flag list.

See [CLI](#cli) for more information.

## Flags That Matter

| Short | Long            | Meaning                                                        |
| ----- | --------------- | -------------------------------------------------------------- |
| `-f`  | `--format`      | `text` or `json`; use `json` for scripting, always              |
| `-q`  | `--quiet`        |  Suppress non-essential output (implied by `--format json`)       |
| `-j`  | `--json-metadata`| Keep only path, line range, kind, score per hit: triage view  |
| `-b`  | `--max-bytes`   | Bound the whole document to N bytes (JSON only; hard error in text) |
| `-m`  | `--max-results` | Maximum total hits                                              |
| `-n`  | `--narrow`      | Restrict results to files named by a candidate document (`FILE` or `-`) |
| `-l`  | `--locate`      | Show file paths only, like `grep -l` (text format)               |
| `-d`  | `--depth`       | `--blast` traversal depth; `-1` walks every depth (default `1`) |
| `-s`  | `--seed-entry`  | `--blast` also seeds from detected entry points                 |
| `-p`  | `--path`        | Repository path (defaults to the current directory)              |

`--blast` turns on the graph traversal; `--via KINDS` restricts which edge kinds it
follows. Both are structural and stay spelled out.

## JSON Contract

<!-- BEGIN GENERATED: json-contract | Auto-generated snippet. Do not edit between markers. -->
Every JSON document carries `schema_version` as its first key. Consumers hard-fail
on a mismatch, naming both versions; re-run the producer with the same `fila`
build.

### `search -f json`

Consumed by `jq` and by any downstream document builder. Schema version `5`
(integer).

| Key                  | Type   | Meaning                                                         |
| -------------------- | ------ | --------------------------------------------------------------- |
| `schema_version`     | int    | Always `5`                                                      |
| `query`              | string | The query that produced the results                             |
| `results`            | array  | Hits, sorted by score descending                                |
| `timing`             | object | Present only with `--scores`; otherwise `null`                  |
| `candidates_applied` | bool   | Present only with `-n`; `false` means the search ran unfiltered |
| `seeds`              | array  | Present only with `--blast`; graph nodes the hits resolved to   |
| `required_by`        | array  | Present only with `--blast`; dependents (blast radius)          |
| `depends_on`         | array  | Present only with `--blast`; nodes the seeds require            |

Each `results[]` entry: `path`, `start_line`, `end_line`, `kind`, `content`,
`score`, plus `signature`, `context_prev`, `context_next` when the index carries
them. Line numbers are 0-based and `end_line` is exclusive.

### `report -f json`

One document, three sections: `schema_version`, `summary`, `index`, `config`.

| Key              | Type   | Meaning                                                                                            |
| ---------------- | ------ | -------------------------------------------------------------------------------------------------- |
| `schema_version` | int    | Always `5`                                                                                         |
| `summary`        | object | Scan totals: `repository`, `total_files`, `total_bytes`, `languages`, `frameworks`, `architecture` |
| `index`          | object | dgrep statistics; `null` when the repo has no `.fila.db`                                           |
| `config`         | object | Effective configuration, see below; never null                                                     |

`config` is the same key set `fila config show` prints, minus its own
`schema_version`: `config_file`, `config_schema_version`, `scanner`, `index`,
`search`, `env`. Every leaf is `{value, source}` where `source` is `env`,
`config`, or `default` (env > fila.toml > built-in default). A repo without a
`fila.toml` reports `config_file: null` with every source `default`; a broken
`fila.toml` is a hard error, so the section is never half-loaded.

The values are the file and default ones: `--no-hash`, `--follow-symlinks`, and
`-i` override the scan for that run only and are not reflected here.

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

### `search --blast` sections

Terminal stage; no consumer requires them. Each node: `node_id`, `name`, `kind`,
`path`, `depth` (edges from the nearest seed), `via` (sorted edge kinds that reached
the node; empty for seeds). Each `seeds[]` entry: `origin`, `label`, `node_id`,
`name`, `kind`, `direct_dependents`, `total_impacted`.

The three keys are absent without `--blast`, never null, so a plain search document
is unchanged.

`--blast` takes `--via KINDS`, a comma-separated allowlist of edge kinds the
traversal follows (default: all but `contains`). It is a traversal filter, not an
output filter: an excluded kind is never followed, so a node reachable by both a
`calls` and an `imports` edge survives `--via imports`. `contains` is rejected
because containment is never a dependency. Valid kinds:

- `imports` — file imports file
- `calls` — function calls function
- `routes_to` — API route dispatches to handler
- `inherits_from` — class extends/implements base
- `depends_on` — general architectural dependency (no producer yet; accepted for round-trip)

`--depth N` bounds the traversal (`-1` walks every depth; default `1`). `--seed-entry`
also seeds from the repository's detected entry points. All three require `--blast`.

### `search --graph-only`

No new keys: the document is the `--blast` document with the retrieval half
emptied — `results` is `[]` and `timing` is `null`. The query is a bare symbol
name matched exactly against the symbol index (`login` never matches
`AuthService::login`); zero matches is an empty `seeds`/`required_by`/`depends_on`
document with exit 0, not an error. No dgrep index or model is opened, so
`--graph-only` runs on a repo that was never indexed.

## Failure Contract

For scripted use, run every JSON-emitting command as:

```sh
fila search "<query>" -f json -q
```

- `-f json -q` outputs exactly one compact document on stdout, one line, no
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
- `--via`, `--depth`, and `--seed-entry` are validated before the index is opened,
  so a bad value fails without a model load.
- Missing model: `fila model init` (or `fila model download <name>`).
- Missing index: `fila index init`.
- Destructive operations (`index init --force`, `config init --force`) require
  confirmation.

Flag convention: single-letter shorts are hot-path tuning (`-m`, `-q`, `-b`,
`-j`, `-n`, `-d`, `-s`); structural options stay spelled out (`--narrow`, `--blast`,
`--via`, `--max-bytes`). Model overrides use `-e` / `--embedder`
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
- `--blast` needs no second command or pipe: the traversal runs on the hits the
  search already returned. `--via`, `--depth`, and `--seed-entry` require it.

Supported languages:

<!-- BEGIN GENERATED: languages | Auto-generated snippet. Do not edit between markers. -->
AST aware

| Language | Extensions | vector | graph |
| -------- | ---------- | ----- | ----- |
| Rust | `.rs` | yes | yes |
| JavaScript | `.js`, `.mjs`, `.cjs`, `.jsx` | yes | yes |
| TypeScript | `.ts`, `.mts`, `.cts` | yes | yes |
| TypeScript (TSX) | `.tsx` | yes | yes |
| Python | `.py`, `.pyi` | yes | yes |
| Go | `.go` | yes | yes |
| Java | `.java` | yes | yes |
| C | `.c`, `.h` | yes | yes |
| C++ | `.cpp`, `.cc`, `.cxx`, `.hpp`, `.hh`, `.hxx` | yes | yes |
| C# | `.cs` | yes | no |
| Ruby | `.rb`, `.rake` | yes | no |
| PHP | `.php` | yes | no |
| Shell | `.sh`, `.bash`, `.zsh` | yes | no |

Line-based search indexes without a grammar

| Language | Extensions |
| -------- | ---------- |
| Swift | `.swift` |
| Kotlin | `.kt`, `.kts` |
| Markdown | `.md`, `.markdown`, `.txt` |
| JSON | `.json` |
| YAML | `.yaml`, `.yml` |
| TOML | `.toml` |
| SQL | `.sql` |
| HTML | `.html`, `.htm` |
| CSS | `.css`, `.scss`, `.sass`, `.less` |
<!-- END GENERATED: languages | Auto-generated snippet. Do not edit between markers. -->

## Contributing

See CONTRIBUTING.md in the repository.

More information at [CONFIG.md](../docs/CONFIG.md) and [FILA-TOML.md](../docs/FILA-TOML.md)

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
