# ref:chains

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