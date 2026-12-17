# filament

`filament` makes code easier to read for machines. It removes the need for `grep`,`read`, and other superfluous commands from ML work by creating semantic graph structures out of codebases, saving token cost and response time. It does not require network connection, does not include telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

## Usage

sh

```
git clone https://github.com/darkshapes/filament
cd filament
npm i
```

Use the `fila` command once installed

sh

```
fila — Semantic code search CLI

Usage: fila <command> [options]

Commands:
  index          Build a knowledge base (chunks + AST graphs + cross-repo edges) without embedding
  embed          Embed new/changed chunks into LanceDB and rebuild the FTS index
  query          Retrieve ranked, reranked chunks for a natural-language or identifier query
  judge          Score candidate answers against preformatted judge output (access via SKILL.md)
  edge-detect    Detect semantic edges from preformatted graph/entity input (access via SKILL.md)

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
