---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Persistent configuration details for `filament`
---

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

These settings live in `[search]` in `fila.toml`. The matching CLI flags override
them for one run only; nothing a flag sets is written back to the file.

| Config key    | CLI flag     | Meaning                                  |
| ------------- | ------------ | ---------------------------------------- |
| `max_results` | `-m`         | Maximum total results per search         |
| `rerank`      | `-r`         | Neural reranking (slower, more accurate) |
| `rerank_top`  | `-t`         | Number of top results to rerank          |
| `rrf_k`       | `--rrf-k`    | RRF k parameter for score fusion         |
| `vector_only` | `-o`         | Vector-only search (disable hybrid FTS)  |

## Environment Settings

| Variable               | Effect                                                                   |
| ---------------------- | ------------------------------------------------------------------------ |
| `FILAMENT_HOME`        | State root: global stores and `projects.json` (default `~/.config/fila`) |
| `FILAMENT_MODEL_CACHE` | Model cache root (default `~/.cache/huggingface/hub`)                    |
| `HF_HOME`              | Respected by huggingface_hub, wins over `FILAMENT_MODEL_CACHE`           |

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
