# `@darkshapes/semantic-core`

`semantic-core` code graph indexer

indexing / retrieval / judging / edge-detection

## Install

To use separately from other components:

```sh
# install
npm install          # or pnpm install
npm run build
```

## API Entrypoints

`KnowledgeIndexer.buildKB`
`KnowledgeIndexer.embedChunks`
`HybridRetriever.retrieve` + `graph-query.ts` helpers
`expertJudge` (preformatted judge input)
`detectSemanticEdges` (preformatted edge input)

## Development

```sh
npm run build   # tsc -b
npm run dev     # tsc -b --watch
```
