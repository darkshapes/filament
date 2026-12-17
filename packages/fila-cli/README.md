# `@darkshapes/fila-cli`

The `fila` command-line interface
terminal controls for `semantic-core` component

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

## Development

```sh
npm run build   # tsc -b
npm run dev     # tsc -b --watch
```
