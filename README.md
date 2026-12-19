<div align="center">

![An elegant, recursive filigree](https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila50.png)

</div>

# filament

`filament` makes code easier to search. Quickly reveal dependencies and find relevant code directly from the command line. For autonomous work, eliminate wasteful `grep`/`read`/`sed` probing. By building a graph and semantic vector store of a codebase, `filament` improves overall efficiency, performance and accuracy. It does not a require network connection, does not provide telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

## Setup

Install prerequisites:

```sh
# (Ubuntu/Debian)
sudo apt-get update
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

# (Fedora/RHEL)
sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup
# MacOS
brew install protobuf openssl pkgconf rustup
```

Build from source:

```sh
git clone https://github.com/darkshapes/filament
cd filament
cargo build --release
```

`fila` standalone app will be in `/target/release` folder

To find callers, run `fila callers <name>` in a repository. This scans source files without a model or index.

For semantic search, indexing and tracing, download the embedding model (~24MB):

```sh
fila model download minilm-l6-q   # or any model from `fila model list`
```

Optionally, download the reranking model (~150MB):

```sh
fila model download reranker-jina-turbo # default
```

**Only the `fila model download` command connects online.**

Though its faster and more reliable to use `fila model`, the models can also be found here:

- [Xenova/all-MiniLM-L6-v2](https://huggingface.co/Xenova/all-MiniLM-L6-v2)
- [jinaai/jina-reranker-v1-turbo-en](https://huggingface.co/jinaai/jina-reranker-v1-turbo-en)

See [Storage](README.md#storage) for location details

## Usage

```sh
filament ultralight code analysis

Usage: fila [OPTIONS] <COMMAND>

Commands:
  search   Search an indexed codebase using natural language
  callers  Find callers by name, including callbacks and nested functions
  index    Build or update the semantic index for a repository
  report   Repository report: structure, architecture graph, and index statistics
  trace    Trace blast radius / dependencies using natural-language search
  model    List, download, and inspect embedding/reranker models
  help     Print this message or the help of the given subcommand(s)

Options:
  -v, --verbose  Verbose diagnostic logging on stderr
  -q, --quiet    Suppress non-essential output (implied by --format json)
  -h, --help     Print help
  -V, --version  Print version
```

### Find callers

```sh
fila callers validatePassword
fila callers process_batch --path brahm/fixtures/fixture_d_mixed --format json
```

Each result lists a definition and its callers with declaration lines. In JavaScript and TypeScript, the label tells you where the call appears.

| Text label | JSON relation | Example |
| --- | --- | --- |
| No label | `called_by` | The function calls `save()` directly. |
| `(via callback)` | `called_by_via_callback` | An inline callback such as `onClick={() => save()}` or `run({ onDone: () => save() })` contains the call. |
| `(via nested function)` | `called_by_via_nested` | A local helper referenced by the function or a method on an object it creates contains the call. |

Each caller appears once. Direct calls take priority, followed by inline callbacks. These links show where the code lives. They do not guarantee that a helper or callback runs.

Filament matches by name. In JS/TS files with static import bindings, a bare call like `save()` only matches a function in another file if `save` is imported. A call like `api.save()` looks for a method unless `api` is a namespace import (`import * as api from "./api"`). In that case, Filament looks for a directly exported function in the resolved module. Renamed imports, re-exports, dynamic calls and methods on different types can still produce missing or incorrect matches.

## Components

```text
filament/
├── agents/
├── brahm/      # `DDharm007/brahm` graph analysis components
├── dgrep/      # `yxanul/demongrep` with mcp and model option complexity removed
├── fila-cli/   # `fila` command launching
├── fila-core/  # filament crate shared integration (forthcoming)
├── README.md   # <--  you are here
```

- Rust 2021, min ver `1.80`
- `tree-sitter 0.25`
- `petgraph 0.8.3`
- `blake3`
- `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`
- `arroy` for approximate nearest neighbor search
- `LMDB` for ACID transactions and persistence

## Storage

| Item            | Location                       |
| --------------- | ------------------------------ |
| Embedding Index | `<repo>/.fila.db`              |
| Global Index    | `~/.config/fila/stores/<hash>` |
| Project map     | `~/.config/fila/projects.json` |
| Model artifacts | `~/.cache/huggingface`         |

Environment overrides:

- `FILAMENT_HOME` — global stores and `projects.json` (useful for CI or multiple configurations)
- `FILAMENT_MODEL_CACHE` — relocate the model cache root
- `HF_HOME` — respected by huggingface_hub; takes precedence over `FILAMENT_MODEL_CACHE`

Repositories should gitignore `.fila.db` files and, optionally, commit a `.filaignore` with extra exclusion patterns.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md)

## Acknowledgements:

- https://github.com/yxanul/demongrep
- https://github.com/DDharm007/brahm
- https://github.com/Mirrowel/Anvil/
- https://github.com/esanmohammad/Anvil
- https://github.com/HackerInRed/SimpliCheck
