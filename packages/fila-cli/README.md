# `@darkshapes/fila-cli`

The `fila` command-line interface driving the LLM-free `semantic-core`
indexing / retrieval / judging / edge-detection stack.

`fila` makes no LLM calls itself. Commands that need a model (judge, edge-detect)
consume **preformatted** caller-supplied input.

## Install

From the repo root:

```sh
# install both workspace packages
npm install          # or pnpm install
# build fila-cli (and semantic-core)
cd fila-cli && npm run build
```

The `fila` binary is exposed via the package `bin` entry.

```sh
fila --help
```

## Commands

| Command | semantic-core entry point |
|---|---|
| `fila index` | `KnowledgeIndexer.buildKB` |
| `fila embed` | `KnowledgeIndexer.embedChunks` |
| `fila query` | `HybridRetriever.retrieve` + `graph-query.ts` helpers |
| `fila judge` | `expertJudge` (preformatted judge input) |
| `fila edge-detect` | `detectSemanticEdges` (preformatted edge input) |

Global options (all commands): `--debug`, `--quiet`.

---

### `fila index`

Build a knowledge base (chunks + AST graphs + cross-repo edges) without
embedding.

```sh
fila index --project <name> --repos <path>[,<path>...] \
  [--force] [--progress|--quiet] [--debug]
```

- `--project` (required) — knowledge base project name.
- `--repos` (required) — one or more repo paths, comma-separated.
- `--force` — full rebuild, ignore cache.
- `--progress` / `--quiet` — logging verbosity.

Produces `~/.fila/knowledge-base/<project>/chunks.json`,
`system_graph_v2.json`, and per-repo `index_meta.json`.

### `fila embed`

Embed new/changed chunks into LanceDB and rebuild the FTS index.

```sh
fila embed --project <name> \
  [--provider <embedding-provider>] [--progress|--quiet] [--debug]
```

- `--project` (required)
- `--provider` — override config embedding provider (e.g. `ollama`, `openai-compatible`, `auto`).

### `fila query`

Retrieve ranked, reranked chunks for a natural-language or identifier query.

```sh
fila query --project <name> --query <text> \
  [--repos <name>[,...]] \
  [--mode <vector|bm25|vector+bm25|vector+graph|vector+bm25+graph|ast>] \
  [--reranker <ollama|cohere|voyage|openai-compatible|none>] \
  [--max-chunks <n>] [--max-tokens <n>] \
  [--graph-context] [--output <json|text>] [--debug]
```

- `--project` (required), `--query` (required)
- `--mode` default `vector+bm25+graph`
- `--reranker` default from config
- `--output` default `text` (JSON emits the full `RetrievalResult`)

### `fila judge`

Score candidate answers against preformatted judge output. No LLM call.

```sh
fila judge --project <name> --query <text> \
  --answers <json-file> --judge-output <json-file> \
  [--expert-chunks <json-file>] \
  [--output <json|text>] [--debug]
```

- `--answers` — `{"mode-a": "answer text", ...}`
- `--judge-output` — preformatted `JudgeOutput` (requires `expert_answer` + per-mode scores)
- `--expert-chunks` — optional `ScoredChunk[]` grounding context

### `fila edge-detect`

Detect semantic edges from preformatted graph/entity input. No LLM call.

```sh
fila edge-detect --project <name> --repo-path <path> \
  --graph <json-file> --preformatted <json-file> \
  [--output <json|text>] [--debug]
```

- `--graph` — existing `GraphifyOutput`/project graph JSON
- `--preformatted` — `SemanticEdgeInput` (`entityList` + `edgesOutput` strings)

## Config

`fila` resolves config via `loadKnowledgeConfig(project)` from
`semantic-core`, reading `FILAMENT_HOME`/`~/.fila` and the project YAML
(`factory.yaml` then `project.yaml`) under `~/.fila/projects/<project>/`.

## Development

```sh
npm run build   # tsc -b
npm run dev     # tsc -b --watch
```
