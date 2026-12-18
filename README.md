<div align="center">

![An elegant, recursive filigree](https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila50.png)

</div>

# filament

filament makes code easier to read for machines. It removes the need for `grep`,`read`, and other superfluous commands from ML work by creating semantic graph structure out of codebases, saving token cost and response time. It does not a require network connection, does not include telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

## Build

```sh
git clone https://github.com/darkshapes/filament
cd filament
cargo build --release
```

`fila` standalone app will be in `/target/release` folder. copy to `/usr/bin`, `$HOME/local/bin`, or `$HOME/Applications`

## Usage

```sh
fila — Semantic code search CLI

Usage: fila <command> [options]

Commands:
  index scan/arch + index (embed)
  search dgrep
  stats  dgrep
  setup dgrep

Run `fila <command> --help` for per-command options.

Global options:
--debug Enable debug logging
--quiet Suppress non-error output
```

## Component Libraries

- `brahm`
- - Rust (Edition 2021, MSRV `1.80`, zero `python`/Node runtime inside BRAHM core)
- - `tree-sitter 0.25`, `petgraph 0.8.3`
- - `blake3`
- - `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`
- `dgrep`
- - `arroy` for approximate nearest neighbor search
- - `LMDB` for ACID transactions and persistence

## Acknowledgements:

https://github.com/yxanul/demongrep
https://github.com/DDharm007/brahm
https://github.com/HackerInRed/SimpliCheck
https://github.com/Mirrowel/Anvil/
https://github.com/esanmohammad/Anvil
