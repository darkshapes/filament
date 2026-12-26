---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Persistent configuration details for `filament`
---

 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

# Filament Configuration

Keeping the `filament` configuration consistent is important. Switching the `model` or `enrich` options after indexing can corrupt the index.

Use care when changing these settings.

## CLI Commands

| Command                    | Action                                                 |
| -------------------------- | ------------------------------------------------------ |
| `fila config init`         | Creates `fila.toml`**\***, or fills in missing data    |
| `fila config init` --force | Overwrites `fila.toml`**\*** completely with defaults. |
| `fila config show`         | Prints current config and location of each setting     |
| `fila config <any >--help` | notes which keys are environment flags                 |

Index and model commands follow the same group shape (`fila index init/show`,
`fila model init/show/download/path`); full tree: [CLI.md](CLI.md)

## `fila search` Per-Run Override Flags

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

## Environment Settings

<!-- BEGIN GENERATED: env-vars | Auto-generated snippet. Do not edit between markers. -->

| Variable                     | Crate                                                    | Purpose                                                                                             |
| ---------------------------- | -------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `DGREP_BATCH_SIZE`           | dgrep                                                    | Batch size: `DGREP_BATCH_SIZE` env > `fila.toml` `[index]` `batching_size` > RAM-adaptive equation. |
| `DGREP_BATCH_SIZE`           | fila-cli                                                 | Tracked environment variables, in the order `config show` lists them.                               |
| `FASTEMBED_CACHE_DIR`        | fila-cli                                                 | Tracked environment variables, in the order `config show` lists them.                               |
| `FILAMENT_HOME`              | dgrep                                                    | The only place env and `dirs` are touched.                                                          |
| `FILAMENT_HOME`              | fila-cli                                                 | Tracked environment variables, in the order `config show` lists them.                               |
| `FILAMENT_MODEL_CACHE`       | dgrep                                                    | The only place env and `dirs` are touched.                                                          |
| `FILAMENT_MODEL_CACHE`       | fila-cli                                                 | Tracked environment variables, in the order `config show` lists them.                               |
| `HF_HOME`                    | fila-cli                                                 | (`$FILAMENT_MODEL_CACHE`, else `~/.cache/huggingface/hub`).                                         |
| `HF_HUB_OFFLINE`             | fila-cli                                                 | Tracked environment variables, in the order `config show` lists them.                               |
| `RUST_LOG`                   | fila-cli                                                 | Tracked environment variables, in the order `config show` lists them.                               |
| <!-- END GENERATED: env-vars | Auto-generated snippet. Do not edit between markers. --> |

## Storage Defaults

| Item            | Location                       |
| --------------- | ------------------------------ |
| Embedding Index | `<repo>/.fila.db`              |
| Global Index    | `~/.config/fila/stores/<hash>` |
| Project map     | `~/.config/fila/projects.json` |
| Model artifacts | `~/.cache/huggingface`         |

## Settings Priority

In these diagrams, left wins over right:

```text
environment or CLI flag → `fila.toml`**\*** → built-in default
```

Model settings have more checks:

```text
environment or CLI flag → `fila.toml`**\*** → model specified in the `fila.db` index → built-in default
```

**\*** See [FILA-TOML.md](FILA-TOML.md) for config file details
