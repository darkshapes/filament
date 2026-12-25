---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Consolidated schema versions and contracts across all filament artifacts
---

# Schema Versions and Contracts

All schema/version constants reside in [`fila_hash::schema`](../fila-hash/src/schema.rs),
the workspace's single source of truth. Crates reference these constants rather than
re-defining values. Incrementing a constant is a breaking component change: existing
artifacts relying on that schema must be regenerated.

| Artifact             | Constant                           | Value   | Type   | Defined in                         |
| -------------------- | ---------------------------------- | ------- | ------ | ---------------------------------- |
| `fila.toml` config   | `CONFIG_SCHEMA_VERSION`            | `"3.0"` | string | `fila-cli/src/config.rs`           |
| JSON document        | `DOCUMENT_SCHEMA_VERSION`          | `1`     | u32    | `fila-cli/src/render.rs`           |
| On-disk vector store | `VECTOR_STORE_SCHEMA_VERSION`      | `2`     | u32    | `dgrep/src/vectordb/types.rs`      |
| `ARCHITECTURE.json`  | `ARCHITECTURE_SCHEMA_VERSION`      | `"3.0"` | string | `grahm/src/architecture/types.rs`  |
| `RepositoryReport`   | `REPOSITORY_REPORT_SCHEMA_VERSION` | `"1.0"` | string | `grahm/src/analysis/aggregator.rs` |
| `GraphExport`        | `GRAPH_EXPORT_SCHEMA_VERSION`      | `"1.0"` | string | `grahm/src/graph/export.rs`        |

## Schema Details

Each entry below lists the artifact's purpose, producer, consumers, failure mode,
and key fields.

### `fila.toml` Config Schema

**Purpose.** Project-wide configuration: `[scanner]` (grahm), `[index]` and `[search]`
(dgrep).

**Version.** `"3.0"` (`CONFIG_SCHEMA_VERSION`).

**Producer/Handler.** `fila-cli::config` — `FilaConfig::init_default`, `load_from_path`,
`find_or_error`, `load_for_indexing`.

**Consumers.** `fila index`, `fila search`, `fila report`, `fila trace`, `fila config show`.

**Failure mode.** Soft. A mismatched `schema_version` loads with a warning pointing at
`fila config init --force`; execution continues.

**See also.** [FILA-TOML.md](FILA-TOML.md) for the full `[scanner]`, `[index]`,
`[search]` key tables.

### JSON Document Schema

**Purpose.** Transient JSON products emitted by `fila -f json`, designed to be piped
between commands. `schema_version` is always the first key (integer `1`).

**Version.** `1` (`DOCUMENT_SCHEMA_VERSION`).

**Producer/Handler.** `fila-cli::render` — `versioned()` helper inserts `schema_version`
first.

**Consumers.** `search`, `index`, `index show`, `report`, `trace`, `config show`,
`model show`, `model download`, `model list`; `trace --attached` consumes `search`
output on stdin.

**Failure mode.** Hard. Consumers name both versions and fail on mismatch; re-run the
producer with the same `fila` build.

**Key fields.** `schema_version` (first), plus command-specific keys. See
[CLI.md](CLI.md) and [PIPES.md](PIPES.md) for per-command key sets.

> `config_schema_version` (in `config show` output) reports the `fila.toml` schema
> version and is distinct from the document's own `schema_version`.

### `ARCHITECTURE.json` Schema

**Purpose.** Inferred application architecture and deep code-intelligence: pattern,
layers, entry points, API routes, data models, dependencies, hotspots, confidence
breakdown.

**Version.** `"3.0"` (`ARCHITECTURE_SCHEMA_VERSION`).

**Producer/Handler.** `grahm::architecture::ArchitectureReport`, produced by
`fila report -o DIR -f json`.

**Consumers.** `fila search --narrow` — allowlist drawn from
`hotspots[].file_path`, `entry_points[].file_path`, `api_routes[].file_path`,
and `layers[].directory_paths`.

**Failure mode.** Hard. Empty allowlist is an error (not a silent pass-through);
schema_version mismatch is also a hard error naming both versions.

**Key fields.** `schema_version`, `grahm_version`, `repository`, `pattern`, `metrics`,
`layers`, `entry_points`, `api_routes`, `data_models`, `dependencies`, `hotspots`,
`confidence_breakdown`, `warnings`.

### `RepositoryReport` Schema

**Purpose.** Broad repo inventory / scan summary: statistics, languages, frameworks,
configurations, files, directories, excluded paths, warnings.

**Version.** `"1.0"` (`REPOSITORY_REPORT_SCHEMA_VERSION`).

**Producer/Handler.** `grahm::analysis::aggregator` — `RepositoryReport`.

**Consumers.** None within the `fila` command set; a standalone report artifact.

**Failure mode.** None at consumption time (no fila command consumes it). Produced
infallibly via `Result`; no version check is performed on read.

**Key fields.** `schema_version`, `grahm_version`, `repository`, `scan_metadata`,
`statistics`, `languages`, `frameworks`, `configurations`, `files[]`,
`directories[]`, `excluded_paths[]`, `warnings[]`.

### `GRAHM_DEPENDENCY_GRAPH.json` Schema

**Purpose.** Serialized dependency graph export: topology summary, nodes, edges,
blast-radius index.

**Version.** `"1.0"` (`GRAPH_EXPORT_SCHEMA_VERSION`).

**Producer/Handler.** `grahm::graph::export::GraphExport`.

**Consumers.** None within the `fila` command set; a standalone report artifact.

**Failure mode.** None at consumption time (no fila command consumes it).

**Key fields.** `version`, `generated_at`, `summary`, `nodes[]`, `edges[]`,
`blast_radius_index`.

### On-disk Vector Store Schema

**Purpose.** LMDB-backed vector store metadata: model name, dimensions, last full
index, format version.

**Version.** `2` (`VECTOR_STORE_SCHEMA_VERSION`), stored in `DbMetadata.version`.

**Producer/Handler.** `dgrep::vectordb::types::DbMetadata::current()`.

**Consumers.** `dgrep::index` — checked on store open.

**Failure mode.** Hard. Stores with a version lower than `2` carry incompatible
digests (pre-`fila-hash` BLAKE3) and must be re-indexed. Checked in
`dgrep/src/index/mod.rs` via `schema_mismatch_error`.

**Key fields.** `model_name`, `dimensions`, `last_full_index`, `version`.
