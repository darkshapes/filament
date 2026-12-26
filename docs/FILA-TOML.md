---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: fila.toml config file description and schema definition
---

 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

# `fila.toml`

Keeping the `filament` configuration consistent is important. Switching `model` or `enrich` options after indexing will impede performance. `fila.toml` is the filament project-wide configuration file that allows for settings to persist. It takes precedence over the default settings, but can be overridden by environment variables **\***

The file must be edited by hand to change settings. Existing values persist through `fila config init`. Unknown keys are rejected. Typos in `fila.toml` will emit an error. A model that does not match the repository index's recorded model will emit a warning.

## Schema

`schema_version` marks the file's schema generation (currently `"3.0"`)
A mismatched version loads with a warning pointing at
`fila config init --force`.

- `[scanner]` is for grahm settings
- `[index]`/`[search]` is for dgrep settings

### `[scanner]` — repository scan (grahm)

| Key                      | Type     | Default                                                                                                                              | Meaning                                                     |
| ------------------------ | -------- | ------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------- |
| `follow_symlinks`        | bool     | `false`                                                                                                                              | Follow directory symlinks while scanning (off for security) |
| `max_file_size_mb`       | int      | `100`                                                                                                                                | Skip files larger than this (1–10,000)                      |
| `calculate_hashes`       | bool     | `true`                                                                                                                               | Compute BLAKE3 integrity fingerprints                       |
| `exclusions.directories` | string[] | `.git`, `node_modules`, `target`, `dist`, `build`, `.next`, `__pycache__`, `.venv`, `venv`, `.idea`, `.vscode`, `.turbo`, `coverage` | Directory names to skip                                     |
| `exclusions.files`       | string[] | `.DS_Store`, `Thumbs.db`                                                                                                             | File names to skip                                          |
| `exclusions.extensions`  | string[] | `tmp`, `swp`, `bak`                                                                                                                  | File extensions to skip                                     |

`fila report --ignore <pattern>` appends to the exclusion lists for one run.

### `[index]` — embedding settings (dgrep)

| Key                     | Type   | Default                        | Meaning                                                                                                                                           |
| ----------------------- | ------ | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `model`                 | string | unset (built-in default model) | Selected embedding model. This must be identical for index and search. `fila model show` shows supported names.                                   |
| `enrich`                | bool   | `false`                        | Feed grahm symbol context into chunks before embedding. Toggling requires a re-index, hence no per-invocation flag                                |
| `max_file_size_mb`      | int    | `2`                            | Files larger than this many MB are skipped during index/sync instead of read and parsed.                                                          |
| `batching_size`         | int    | unset (RAM-adaptive)           | Fixed batch size for embedding. Precedence: `DGREP_BATCH_SIZE` env > this key > RAM-adaptive equation from model dimensions and available memory. |
| `adaptive_batch_min`    | int    | `64`                           | Lower clamp of the RAM-adaptive batch-size equation.                                                                                              |
| `adaptive_batch_factor` | int    | `2`                            | Multiplier on `adaptive_batch_min` per doubling of available memory; batch size grows with RAM and shrinks with model dimensions.                 |

#### `[search]` — retrieval tuning (dgrep)

<!-- BEGIN GENERATED: search-config | Auto-generated snippet. Do not edit between markers. -->

These settings live in `[search]` in `fila.toml`. The matching CLI flags override
them for one run only; nothing a flag sets is written back to the file.

| Config key                        | Type                                                     | CLI flag  | Meaning                                  |
| --------------------------------- | -------------------------------------------------------- | --------- | ---------------------------------------- |
| `max_results`                     | int                                                      | `-m`      | Maximum total results per search         |
| `rerank`                          | bool                                                     | `-r`      | Neural reranking (slower, more accurate) |
| `rerank_top`                      | int                                                      | `-t`      | Number of top results to rerank          |
| `rrf_k`                           | float                                                    | `--rrf-k` | RRF k parameter for score fusion         |
| `vector_only`                     | bool                                                     | `-o`      | Vector-only search (disable hybrid FTS)  |
| <!-- END GENERATED: search-config | Auto-generated snippet. Do not edit between markers. --> |

## Example Config

```toml
schema_version = "3.0"

[scanner]
max_file_size_mb = 250

[scanner.exclusions]
directories = [".git", "vendor", "node_modules"]

[index]
model = "minilm-l6-q"
enrich = true
max_file_size_mb = 5

[search]
max_results = 50
rerank = true
```

**\*** See [CONFIG.md](CONFIG.md) for these options
