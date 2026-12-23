<div align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_dark_clear.png">
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_light_clear.png">
  <img alt="An elegant, recursive filigree" src="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_dark_clear.png" width="50%">
</picture></div>

**`filament`** makes code easier to search. Quickly reveal dependencies and find relevant code directly from the command line. For autonomous work, eliminate wasteful `grep`/`read`/`sed` probing. By building a hybrid graph and semantic vector store of a codebase, `filament` improves overall retrieval efficiency, performance and accuracy while providing a natural language tool useful for both manual and automated CLI use. It does not a require network connection, does not report telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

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

Download the embedding model (~24MB):

```sh
fila model download minilm-l6-q   # or any model from `fila model list`
```

Optionally, download the reranking model (~150MB):

```sh
fila model download reranker-jina-turbo # default
```

**Only the `fila model download` command connects online.** Commands will fail if models are not downloaded.

Though its faster and more reliable to use `fila model`, the model repositories can also be found here:

- [Xenova/all-MiniLM-L6-v2](https://huggingface.co/Xenova/all-MiniLM-L6-v2)
- [jinaai/jina-reranker-v1-turbo-en](https://huggingface.co/jinaai/jina-reranker-v1-turbo-en)

See [Storage](README.md#storage) for expected location

## Usage

```sh
filament ultralight code analysis

Usage: fila [OPTIONS] <COMMAND>

Commands:
  search  Search an indexed codebase using natural language
  index   Build or update the semantic index for a repository
  trace   Trace blast radius / dependencies using natural-language search
  report  General repository information. Structure, architecture graph, and index statistics
  config  Manage filament configuration (see `docs/FILA-TOML.md`)
  model   List, download, and inspect embedding/reranker models
  help    Print this message or the help of the given subcommand(s)

Options:
  -v, --verbose  Verbose diagnostic logging on stderr
  -q, --quiet    Suppress non-essential output (implied by --format json)
  -h, --help     Print help
  -V, --version  Print version
```

> [!NOTE]
> Repositories should gitignore `.fila.db` files and, optionally, commit a `.filaignore` with extra exclusion patterns.

## Components

File structure:

```text
filament/
├── dgrep/        # Vector search and embedding database library. Distilled from `yxanul/demongrep`
├── docs/         # Specific configuration details and settings descriptions
├── fila-cli/     # `fila` terminal command line interface
├── fila-hash/    # Domain-separated BLAKE3 hash fingerprinting
├── fila-syntax/  # Tree-sitter, grammars, AST parsing, tree helpers
├── grahm/        # Graphing and repo analysis library. Distilled from `DDharm007/brahm`
├── README.md     # <--  you are here
```

External dependencies:

- Rust 2021, min ver `1.80`
- `tree-sitter 0.25` (only via `fila-syntax`)
- `petgraph 0.8.3`
- `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`
- `arroy` approximate nearest neighbor search
- `LMDB` for ACID transactions and persistence

## Configuration

See [CONFIG.md](docs/CONFIG.md) and [FILA-TOML.md](docs/FILA-TOML.md)

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) and [TODO.md](/docs/TODO.md)

Code assisted using:

- https://hf.co/ggml-org/Qwen4-35B-A3B-GGUF (local)
- https://hf.co/ggml-org/NVIDIA-Nemotron-3.5-Super-VL-120B-A12B-GGUF (local)

## Acknowledgements

- https://github.com/yxanul/demongrep basis for dgrep library
- https://github.com/DDharm007/brahm basis for grahm library
- https://github.com/Mirrowel/Anvil/ project basis

## Prior Art

- https://github.com/zvec-ai/zvec-grep/
- https://github.com/colbymchenry/codegraph
- https://github.com/flupkede/codesearch
- https://github.com/Ryandonofrio3/osgrep
- https://github.com/mixedbread-ai/mgrep
- https://github.com/esanmohammad/Anvil
