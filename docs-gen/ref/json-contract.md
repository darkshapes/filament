# ref:json-contract

Every JSON document carries `schema_version` as its first key. Consumers hard-fail
on a mismatch, naming both versions; re-run the producer with the same `fila`
build.

### `search -f json`

Consumed by `jq` and by any downstream document builder. Schema version `5`
(integer).

| Key                  | Type   | Meaning                                                         |
| -------------------- | ------ | --------------------------------------------------------------- |
| `schema_version`     | int    | Always `5`                                                      |
| `query`              | string | The query that produced the results                             |
| `results`            | array  | Hits, sorted by score descending                                |
| `timing`             | object | Present only with `--scores`; otherwise `null`                  |
| `candidates_applied` | bool   | Present only with `-n`; `false` means the search ran unfiltered |
| `seeds`              | array  | Present only with `--blast`; graph nodes the hits resolved to   |
| `required_by`        | array  | Present only with `--blast`; dependents (blast radius)          |
| `depends_on`         | array  | Present only with `--blast`; nodes the seeds require            |

Each `results[]` entry: `path`, `start_line`, `end_line`, `kind`, `content`,
`score`, plus `signature`, `context_prev`, `context_next` when the index carries
them. Line numbers are 0-based and `end_line` is exclusive.

### `report -f json`

One document, three sections: `schema_version`, `summary`, `index`, `config`.

| Key              | Type   | Meaning                                                                                            |
| ---------------- | ------ | -------------------------------------------------------------------------------------------------- |
| `schema_version` | int    | Always `5`                                                                                         |
| `summary`        | object | Scan totals: `repository`, `total_files`, `total_bytes`, `languages`, `frameworks`, `architecture` |
| `index`          | object | dgrep statistics; `null` when the repo has no `.fila.db`                                           |
| `config`         | object | Effective configuration, see below; never null                                                     |

`config` is the same key set `fila config show` prints, minus its own
`schema_version`: `config_file`, `config_schema_version`, `scanner`, `index`,
`search`, `env`. Every leaf is `{value, source}` where `source` is `env`,
`config`, or `default` (env > fila.toml > built-in default). A repo without a
`fila.toml` reports `config_file: null` with every source `default`; a broken
`fila.toml` is a hard error, so the section is never half-loaded.

The values are the file and default ones: `--no-hash`, `--follow-symlinks`, and
`-i` override the scan for that run only and are not reflected here.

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

### `search --blast` sections

Terminal stage; no consumer requires them. Each node: `node_id`, `name`, `kind`,
`path`, `depth` (edges from the nearest seed), `via` (sorted edge kinds that reached
the node; empty for seeds). Each `seeds[]` entry: `origin`, `label`, `node_id`,
`name`, `kind`, `direct_dependents`, `total_impacted`.

The three keys are absent without `--blast`, never null, so a plain search document
is unchanged.

`--blast` takes `--via KINDS`, a comma-separated allowlist of edge kinds the
traversal follows (default: all but `contains`). It is a traversal filter, not an
output filter: an excluded kind is never followed, so a node reachable by both a
`calls` and an `imports` edge survives `--via imports`. `contains` is rejected
because containment is never a dependency. Valid kinds:

- `imports` — file imports file
- `calls` — function calls function
- `routes_to` — API route dispatches to handler
- `inherits_from` — class extends/implements base
- `depends_on` — general architectural dependency (no producer yet; accepted for round-trip)

`--depth N` bounds the traversal (`-1` walks every depth; default `1`). `--seed-entry`
also seeds from the repository's detected entry points. All three require `--blast`.

### `search --graph-only`

No new keys: the document is the `--blast` document with the retrieval half
emptied — `results` is `[]` and `timing` is `null`. The query is a bare symbol
name matched exactly against the symbol index (`login` never matches
`AuthService::login`); zero matches is an empty `seeds`/`required_by`/`depends_on`
document with exit 0, not an error. No dgrep index or model is opened, so
`--graph-only` runs on a repo that was never indexed.

## Failure Contract

For scripted use, run every JSON-emitting command as:

```sh
fila search "<query>" -f json -q
```

- `-f json -q` outputs exactly one compact document on stdout, one line, no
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
- `--via`, `--depth`, and `--seed-entry` are validated before the index is opened,
  so a bad value fails without a model load.
- Missing model: `fila model init` (or `fila model download <name>`).
- Missing index: `fila index init`.
- Destructive operations (`index init --force`, `config init --force`) require
  confirmation.

Flag convention: single-letter shorts are hot-path tuning (`-m`, `-q`, `-b`,
`-j`, `-n`, `-d`, `-s`); structural options stay spelled out (`--narrow`, `--blast`,
`--via`, `--max-bytes`). Model overrides use `-e` / `--embedder`
(`-c` means `--content` on `search`).
