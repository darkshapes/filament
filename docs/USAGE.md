---
language:
  - en
library_name: filament
license_name: blessing
description: Command line help instructions
---
 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

# Usage

## Command Tree

Single-letter short arguments are tuned for 'hot-path' piping; structural
options use the spelled-out form. `index`, `config`, and `model` are command
groups: each requires a subcommand; running one bare prints its help. Full
JSON shapes: [CLI.md](CLI.md)

### Index Progress

`fila index init` reports progress in three modes:

| Mode              | Behavior                                           |
| ----------------- | -------------------------------------------------- |
| default           | embeddings progress bar (terminal output only)     |
| `-v`              | Per-file and per-batch text lines, no progress bar |
| `-q` or `-f json` | JSON documents only on stdout, no progress bar     |

<!-- BEGIN GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->
## Advanced Chaining

- `search --blast` analyzes the hits it just found: one command, no pipe
- a `report` candidate document narrows `search` with `-n`

automated runs can generate compact documents with no diagnostics

- `-f json -q` or `-j` for metadata-only hits
- `-b N` to bound document size

An example chain to narrow retrieval to graph-relevant files, then report blast radius:

```sh
fila report -o .fila -f json
fila search "auth middleware" -n .fila/ARCHITECTURE.json -m 10 --blast -d 2 -f json -q \
  | jq -c '{required_by: [.required_by[].name]}'
```

Shorter variants:

```sh
# blast radius of the top hits, no candidate document
fila search "auth middleware" --blast -f json -q

# candidate document from stdin
jq -c '{paths: ["src/auth", "src/middleware"]}' \
  | fila search "token validation" -n - -f json -q
```

`search --graph-only` skips retrieval entirely: the query is a bare symbol name,
matched exactly against the symbol index. No index, no model, no embeddings —
the document is the same `--blast` shape with an empty `results` array:

```sh
# who requires AuthService, no vector store in sight
fila search AuthService --graph-only --blast -d 2 -f json -q \
  | jq -r '.required_by[].name'

# the same traversal through jq: names of everything it depends on
fila search AuthService --graph-only --blast -f json -q \
  | jq -c '{depends_on: [.depends_on[].name]}'
```

## `jq` Recipes

```sh
# paths only, best hit first
fila search "auth middleware" -f json -q | jq -r '.results[].path'

# path and line range per hit (equivalent to -j)
fila search "auth" -j -f json -q \
  | jq -r '.results[] | "\(.path):\(.start_line)-\(.end_line)"'

# names of everything that requires the seeds
fila search "auth" --blast -f json -q | jq -r '.required_by[].name'

# nodes that require the seeds, grouped by file
fila search "auth" --blast -f json -q \
  | jq -r '.required_by | group_by(.path)[] | "\(.[0].path): \(length)"'

# candidate allowlist from hotspots, piped straight into search
fila report -o .fila -f json -q
jq '{paths: [.hotspots[].file_path]}' .fila/ARCHITECTURE.json \
  | fila search "auth" -n - -f json -q
```
<!-- END GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->
