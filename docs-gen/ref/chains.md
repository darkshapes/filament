# ref:chains

## Advanced Chaining

- `search` output can feed `trace --attached`
- a `report` candidate document narrows `search` with `-n`

`trace --interactive` (`-i`) browses the same results in a ratatui accordion —
one collapsible section per traversal depth, collapsed by default past 20 entries
instead of truncated. It needs a terminal and conflicts with `-f`.

automated runs can generate compact documents with no diagnostics

- `-f json -q` or `-j` for metadata-only hits
- `-b N` to bound document size

An example chain to narrow retrieval to graph-relevant files, then report blast radius:

```sh
fila report -o .fila -f json
fila search "auth middleware" -n .fila/ARCHITECTURE.json -m 10 -f json -q \
  | fila trace --attached -d 2 -f json -q \
  | jq -c '{required_by: [.required_by[].name]}'
```

Shorter variants:

```sh
# search into trace, no candidate document
fila search "auth middleware" -f json -q | fila trace --attached -f json -q

# candidate document from stdin
jq -c '{paths: ["src/auth", "src/middleware"]}' \
  | fila search "token validation" -n - -f json -q
```

## `jq` Recipes

```sh
# paths only, best hit first
fila search "auth middleware" -f json -q | jq -r '.results[].path'

# path and line range per hit (equivalent to -j)
fila search "auth" -j -f json -q \
  | jq -r '.results[] | "\(.path):\(.start_line)-\(.end_line)"'

# names of everything that requires the seeds
fila trace --attached -f json -q | jq -r '.required_by[].name'

# nodes that require the seeds, grouped by file
fila trace --attached -f json -q \
  | jq -r '.required_by | group_by(.path)[] | "\(.[0].path): \(length)"'

# candidate allowlist from hotspots, piped straight into search
fila report -o .fila -f json -q
jq '{paths: [.hotspots[].file_path]}' .fila/ARCHITECTURE.json \
  | fila search "auth" -n - -f json -q
```
