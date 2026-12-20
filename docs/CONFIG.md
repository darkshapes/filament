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

## `fila search` Flags

| Flag          | Meaning                                  |
| ------------- | ---------------------------------------- |
| `max_results` | Maximum total results per search         |
| `rerank`      | Neural reranking (slower, more accurate) |
| `rerank_top`  | Number of top results to rerank          |
| `rrf_k`       | RRF k parameter for score fusion         |
| `vector_only` | Vector-only search (disable hybrid FTS)  |

> [!NOTE]
> Using`-m/--max-results`, `--rrf-k`, `--rerank-top` changes `fila.toml`**\*** settings
> and will persist through multiple runs.
> Using `--rerank` and `--vector-only` will apply the change for just one run.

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
