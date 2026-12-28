---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Piping filament commands together with chains, JSON shapes, agent contract
---
 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

# Piping `fila` Commands

`fila` commands chain: one stage's JSON output feeds the next stage's input, so an
agent (or a shell) covers a codebase with fewer round-trips than a
`grep`/`read`/`sed` loop. This page documents the chains, the JSON shapes at each
seam, the agent contract, and `jq` recipes.

## Canonical Chains

<!-- BEGIN GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->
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
<!-- END GENERATED: chains | Auto-generated snippet. Do not edit between markers. -->

## JSON Shapes and Schema Versions

<!-- BEGIN GENERATED: json-contract | Auto-generated snippet. Do not edit between markers. -->
Every JSON document carries `schema_version` as its first key. Consumers hard-fail
on a mismatch, naming both versions; re-run the producer with the same `fila`
build.

### `search -f json`

Consumed by `trace --attached` and by `jq`. Schema version `2` (integer).

| Key                  | Type   | Meaning                                                        |
| -------------------- | ------ | -------------------------------------------------------------- |
| `schema_version`     | int    | Always `2`                                                      |
| `query`              | string | The query that produced the results                             |
| `results`            | array  | Hits, sorted by score descending                                |
| `timing`             | object | Present only with `--scores`; otherwise `null`                  |
| `candidates_applied` | bool   | Present only with `-n`; `false` means the search ran unfiltered |

Each `results[]` entry: `path`, `start_line`, `end_line`, `kind`, `content`,
`score`, plus `signature`, `context_prev`, `context_next` when the index carries
them. Line numbers are 0-based and `end_line` is exclusive. `trace --attached`
requires `query`, `results` (non-empty), and `schema_version`; the rest is ignored.

### `ARCHITECTURE.json` (from `report -o DIR -f json`)

Consumed by `search --narrow`. Schema version `"3.0"` (string). The
allowlist is drawn from `hotspots[].file_path`, `entry_points[].file_path`,
`api_routes[].file_path`, and `layers[].directory_paths` (directory prefixes). An
empty allowlist is an error, not a silent pass-through.

### `search --narrow` also accepts bare path lists

```json
{ "paths": ["src/auth", "src/main.rs"] }
```

or a top-level JSON array of strings. Entries are files or directory prefixes,
relative to the repository root; a hit matches an entry when it is the entry or
sits under it. Build these with `jq` from any source.

### `trace -f json`

Terminal stage; no consumer requires it. Schema version `2` (integer).

| Key          | Type  | Meaning                                            |
| ------------ | ----- | -------------------------------------------------- |
| `query`      | string | The seed query                                     |
| `seeds`      | array | Seeds resolved to graph nodes, with `total_impacted` |
| `required_by` | array | Dependents (blast radius), union across all seeds  |
| `depends_on` | array | Nodes reachable via dependency edges             |

Each node: `node_id`, `name`, `kind`, `path`, `depth` (edges from the nearest seed), `via` (sorted edge kinds that reached the node; empty for seeds).

`trace` also takes `--via KINDS`, a comma-separated allowlist of edge kinds the
traversal follows (default: all but `contains`). It is a traversal filter, not an
output filter: an excluded kind is never followed, so a node reachable by both a
`calls` and an `imports` edge survives `--via imports`. `contains` is rejected
because containment is never a dependency. Valid kinds:

- `imports` — file imports file
- `calls` — function calls function
- `routes_to` — API route dispatches to handler
- `inherits_from` — class extends/implements base
- `depends_on` — general architectural dependency (no producer yet; accepted for round-trip)

## Failure Contract

For scripted use, run every JSON-emitting command as:

```sh
fila search "<query>" -f json -q
```

- `-f json -q` emits exactly one compact document on stdout, one line, no
  diagnostics, no timing breakdown unless `--scores` is given.
- `-j` / `--json-metadata` keeps only `path`, `start_line`, `end_line`, `kind`,
  `score` per result: the triage view before spending context on content.
- `-b N` / `--max-bytes N` bounds the whole document to `N` bytes: content is
  halved first, then trailing (weakest) results are dropped. What was cut appears
  in a `truncated: {content, results}` key only when something actually was; an
  unbounded or already-fitting document is byte-identical to the plain one.
- `-b` and `-j` are hard errors in text format.
- `-n` preflights the allowlist against the index: zero overlap means the search
  runs unfiltered and the document says so (`candidates_applied: false`) rather
  than failing or silently narrowing.
- Missing model: `fila model init` (or `fila model download <name>`).
- Missing index: `fila index init`.
- Destructive operations (`index init --force`, `config init --force`) require
  confirmation.

Flag convention: single-letter shorts are hot-path tuning (`-m`, `-q`, `-b`,
`-j`, `-n`, `-a`); structural options stay spelled out (`--narrow`,
`--attached`, `--max-bytes`). Model overrides use `-e` / `--embedder`
(`-c` means `--content` on `search`).
<!-- END GENERATED: json-contract | Auto-generated snippet. Do not edit between markers. -->

## Schema Compatibility

`schema_version` is checked at every seam:

| Producer         | Consumer           | Version       |
| ---------------- | ------------------ | ------------- |
| `search -f json` | `trace --attached` | `1` (int)     |
| `report -o DIR`  | `search --narrow`  | `"3.0"` (str) |

A mismatch is a clear error naming the producer version and the consumer version;
the fix is to re-run the producer with the same `fila` build.
