# `fila.toml` reference

`fila.toml` is filament's project-wide configuration file. It is owned by
filament as a whole: `[scanner]` configures brahm's repository scan, while
`[index]` and `[search]` pin the dgrep settings that must not drift between
invocations (a model or `enrich` change silently corrupts the index).

Run `fila config init` to write one (missing keys are completed on later
runs; existing values are never touched), `fila config show` to print the
effective configuration with per-key sources, and hand-edit the file to
change settings.

## Precedence

```
environment  >  fila.toml  >  built-in default
```

- Most settings resolve as **CLI flag > `fila.toml` > built-in default** at
  the `fila` boundary; `--help` for each command notes which keys a flag
  overrides.
- Cache directories are env-var-driven by design (see below) and take
  precedence over everything; `fila config show` reports them under `[env]`.
- `index.model` for **search** adds one more tier: flag > `[index] model` >
  the index's recorded model > built-in default. A model that disagrees with
  the index's recorded model warns on stderr.

Unknown keys are rejected: a typo in `fila.toml` fails loudly instead of
silently using defaults.

## Schema

`schema_version` marks the file's schema generation (currently `"3.0"`); a
mismatched version loads with a warning pointing at
`fila config init --force`.

### `[scanner]` — repository scan (brahm)

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `follow_symlinks` | bool | `false` | Follow directory symlinks while scanning (off for security) |
| `max_file_size_mb` | int | `100` | Skip files larger than this (1–10,000) |
| `calculate_hashes` | bool | `true` | Compute BLAKE3 integrity fingerprints |
| `exclusions.directories` | string[] | `.git`, `node_modules`, `target`, `dist`, `build`, `.next`, `__pycache__`, `.venv`, `venv`, `.idea`, `.vscode`, `.turbo`, `coverage` | Directory names to skip |
| `exclusions.files` | string[] | `.DS_Store`, `Thumbs.db` | File names to skip |
| `exclusions.extensions` | string[] | `tmp`, `swp`, `bak` | File extensions to skip |

`fila report --exclude <pattern>` appends to the exclusion lists for one run.

### `[index]` — embedding settings (dgrep)

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `model` | string | unset (built-in default model) | Embedding model; must match between index and search — pin it here to prevent drift. Valid names: `fila model list` |
| `enrich` | bool | `false` | Feed brahm symbol context into chunks before embedding. Changes embeddings: toggling requires a re-index, which is why there is no per-invocation flag |

### `[search]` — retrieval tuning (dgrep)

| Key | Type | Default | Meaning |
|-----|------|---------|---------|
| `max_results` | int | `25` | Maximum total results per search |
| `rerank` | bool | `false` | Neural reranking (slower, more accurate) |
| `rerank_top` | int | `50` | Number of top results to rerank |
| `rrf_k` | float | `20.0` | RRF k parameter for score fusion |
| `vector_only` | bool | `false` | Vector-only search (disable hybrid FTS) |

Flag overrides: `-m/--max-results`, `--rrf-k`, `--rerank-top` win outright;
`--rerank` and `--vector-only` can turn a setting **on** for one run but
cannot switch a config-pinned `true` off.

## Example

```toml
schema_version = "3.0"

[scanner]
max_file_size_mb = 250

[scanner.exclusions]
directories = [".git", "vendor", "node_modules"]

[index]
model = "minilm-l6-q"
enrich = true

[search]
max_results = 50
rerank = true
```

## Environment variables (cache dirs, not in `fila.toml`)

| Variable | Effect |
|----------|--------|
| `FILAMENT_HOME` | State root: global stores and `projects.json` (default `~/.config/fila`) |
| `FILAMENT_MODEL_CACHE` | Model cache root (default `~/.cache/huggingface/hub`) |
| `HF_HOME` | Respected by huggingface_hub; wins over `FILAMENT_MODEL_CACHE` |

`fila config show` lists every tracked env var and the resolved cache
directories under `[env]`.