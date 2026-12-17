![An elegant, recursive filigree](https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila50.png)

# filament

`filament` makes code easier to read for machines. It removes the need for `grep`,`read`, and other superfluous commands from ML work by creating semantic graph structure out of codebases, saving token cost and response time. It does not a require network connection, does not include telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

## Build

```sh
git clone https://github.com/darkshapes/filament
cd filament
npm install typescript
npm install
npm run build
```

`fila` executable will be in `/bin` folder. copy to `/usr/bin`, `$HOME/local/bin`, or `$HOME/Applications`

## Usage

```sh
fila — Semantic code search CLI

Usage: fila <command> [options]

Commands:
  index          Build a knowledge base (chunks + AST graphs + cross-repo edges) without embedding
  embed          Embed new/changed chunks into LanceDB and rebuild the FTS index
  query          Retrieve ranked, reranked chunks for a natural-language or identifier query
  judge          Score candidate answers against preformatted judge output (accessible via SKILL.md)
  edge-detect    Detect semantic edges from preformatted graph/entity input (accessible via SKILL.md)

Run `fila <command> --help` for per-command options.

Global options:
--debug Enable debug logging
--quiet Suppress non-error output
```

## Component Libraries

- tree-sitter - AST parsing
- LanceDB - local, lightweight vector storage
- Transformers.js - running neural net
- TriPrism-Lite-V4 - neural net reranking

## Acknowledgements:

https://github.com/HackerInRed/SimpliCheck
https://github.com/Mirrowel/Anvil/
https://github.com/esanmohammad/Anvil
