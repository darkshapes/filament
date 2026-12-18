<div align="center">

![An elegant, recursive filigree](https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila50.png)

</div>

# filament

filament makes code easier to search for machines. It eliminates `grep` and `read` probing from autonomous work by building a graph and semantic vector store of a codebase, improving efficiency, performance and accuracy. It does not a require network connection, does not provide telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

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
cargo build --workspace --release
```

`fila` standalone app will be in `/target/release` folder

Download the embedding model

## Usage

```sh
fila — Semantic code search CLI

Usage: fila <command> [options]

Commands:
  index scan/arch + index (embed)
  search dgrep
  report unified structure + architecture graph + index stats
  model dgrep
  setup dgrep

Run `fila <command> --help` for per-command options.

Global options:
--debug Enable debug logging
--quiet Suppress non-error output
```

## Component Libraries

```text
filament/
├── brahm/      # `DDharm007/brahm` graph analysis components
├── dgrep/      # `yxanul/demongrep` with mcp and model option complexity removed
├── fila-cli/   # `fila` command launching
├── fila-core/  # filament crate shared integration
```

- - Rust (Edition 2021, MSRV `1.80`, zero `python`/Node runtime inside BRAHM core)
- - `tree-sitter 0.25`, `petgraph 0.8.3`
- - `blake3`
- - `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`
- - `arroy` for approximate nearest neighbor search
- - `LMDB` for ACID transactions and persistence

## Acknowledgements:

- https://github.com/yxanul/demongrep
- https://github.com/DDharm007/brahm
- https://github.com/HackerInRed/SimpliCheck
- https://github.com/Mirrowel/Anvil/
- https://github.com/esanmohammad/Anvil
