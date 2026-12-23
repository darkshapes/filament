<div align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_dark_clear.png">
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_light_clear.png">
  <img alt="An elegant, recursive filigree" src="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_dark_clear.png" width="50%">
</picture></div>

**`filament`** makes code easier to search. Quickly reveal dependencies and find relevant symbols directly from the command line. Leave autonomous `grep`/`read`/`sed` probing behind. By building a hybrid graph and semantic vector store of a codebase, `filament` provides a tool driven by natural language that handles retrieval efficiency, performance and accuracy in a format suitable for manual and automated use. It does not a require network connection, does not report telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

More project rationale and details [WHY.md](docs/WHY.md)

## Setup

![Linux](https://darkshapes.org/img/linux.svg)<sup> shell</sup>
![MacOS](https://darkshapes.org/img/macos.svg)<sup> Terminal</sup>

See [SETUP.md](docs/SETUP.md)

## Usage

```zsh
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

## Components

File structure:

```text
filament/
├── dgrep/        # Vector search and embedding database library. Distilled from `yxanul/demongrep`
├── docs/         # Specific configuration details and settings descriptions
├── fila-cli/     # `fila` command line interface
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

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) and [TODO.md](/docs/TODO.md)

## Assistance Disclosure

Code assisted using:

- https://hf.co/ggml-org/Qwen4-35B-A3B-GGUF (local)
- https://hf.co/ggml-org/NVIDIA-Nemotron-3.5-Super-VL-120B-A12B-GGUF (local)

## Acknowledgements

- https://github.com/yxanul/demongrep basis for dgrep library
- https://github.com/DDharm007/brahm basis for grahm library
- https://github.com/Mirrowel/Anvil/ project basis
