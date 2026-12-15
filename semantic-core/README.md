# filament

`filament` makes code easier to read for machines. It removes the need for `grep`,`read`, and other superfluous commands from ML work by creating semantic graph structures out of codebases, saving token cost and response time. It does not require network connection, does not include telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

## Usage

```
git clone https://github.com/darkshapes/filament
cd filament
npm i
```

Use the `fila` command once installed

## Component Libraries

- tree-sitter - AST parsing
- BM25 - heuristic reranking
- LanceDB - local, lightweight vector storage
- Transformers.js - running neural net
- TriPrism-Lite-V4 - neural net reranking

## Acknowledgements:

https://github.com/HackerInRed/SimpliCheck
https://github.com/Mirrowel/Anvil/
https://github.com/esanmohammad/Anvil
