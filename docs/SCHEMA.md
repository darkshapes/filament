---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Consolidated schema versions and contracts across all filament artifacts
---

# Schema Versions and Contracts

## Overview

All schema/version constants reside in [`fila_hash::schema`](../fila-hash/src/schema.rs).
Crates reference this single source of truth. Incrementing the constant is essentially
a breaking component change indicating existing artifacts relying on that schema must be regenerated.

Some schema, like `fila.toml` config, fail gracefully and will only pass unused or extra information between
handlers. Other schema, like models, are absolute and cannot proceed until a rewrite. These nuances are detailed here.

| Artifact             | Constant                           | Value   | Type   | File                               |
| -------------------- | ---------------------------------- | ------- | ------ | ---------------------------------- |
| `fila.toml` config   | `CONFIG_SCHEMA_VERSION`            | `"3.0"` | string | `fila-cli/src/config.rs`           |
| JSON document        | `DOCUMENT_SCHEMA_VERSION`          | `1`     | u32    | `fila-cli/src/render.rs`           |
| On-disk vector store | `VECTOR_STORE_SCHEMA_VERSION`      | `2`     | u32    | `dgrep/src/vectordb/types.rs`      |
| `ARCHITECTURE.json`  | `ARCHITECTURE_SCHEMA_VERSION`      | `"3.0"` | string | `grahm/src/architecture/types.rs`  |
| `RepositoryReport`   | `REPOSITORY_REPORT_SCHEMA_VERSION` | `"1.0"` | string | `grahm/src/analysis/aggregator.rs` |
| `GraphExport`        | `GRAPH_EXPORT_SCHEMA_VERSION`      | `"1.0"` | string | `grahm/src/graph/export.rs`        |

## Schema Details

### `fila.toml` Config Schema

The `schema_version` key marks the config file's schema generation.

Handlers: `fila-cli::config`.

Failure : Soft. A mismatched version loads with a warning pointing at `fila config init --force`.

See [FILA-TOML.md](FILA-TOML.md) for the full `[scanner]`, `[index]`, `[search]` key tables.

### JSON Document Schema

Every `fila -f json` document carries `schema_version` as its
first key. These documents are meant to be transient products of the search process
due to the nature of evolving code bases, and interchangeable in order to facilitate
piping commands together. The command which produces the files should be run with
the same `fila` build.

Handlers: `search`, `index`, `index show`, `report`, `trace`, `config show`,
`model show`, `model download`, `model list`, and `trace --attached` input.

Failure Mode: Hard. Consumers name mismatched versions and fail.

> [!NOTE]
> `config_schema_version` reports `fila.toml` version when `config show` is run.
> This value is distinct from the document's own `schema_version`

### `ARCHITECTURE.json` schema

Inferred application architecture and deep code-intelligence.
(a subtype of JSON Documents?)

Handlers: `fila report -o DIR -f json`, `search --narrow`,
allowlists drawn from `hotspots[].file_path`, `entry_points[].file_path`,
`api_routes[].file_path`, and `layers[].directory_paths`,
grahm::architecture::ArchitectureReport

Failure Mode: Hard for an empty allowlist.

### `RepositoryReport` schema

The grahm repository analyzer, a broad repo inventory/scan summary.(a subtype of JSON Documents?)
Not consumed by another fila command.

Handlers: grahm::analysis::aggregator

Fields: `schema_version`, `grahm_version`, `repository`, `scan_metadata`,
`statistics`, `languages`, `frameworks`, `configurations`, `files[]`,
`directories[]`, `excluded_paths[]`, `warnings[]`.

Failure Mode: ??

### `GRAHM_DEPENDENCY_GRAPH.json` schema

The grahm graph export (a subtype of JSON Documents?)

Fields: `version`, `generated_at`, `summary`, `nodes[]`, `edges[]`, `blast_radius_index`.

Failure Mode: ??

### On-disk vector store schema

Hashing and model report structure. Migrated to `2` when content hashing
moved from raw SHA-256 `demongrep` standard to `fila-hash` domain-separated BLAKE3
`grahm` standard.

Handlers: `DbMetadata.version`

Failure Mode: Hard. Stores with a lower version carry incompatible digests
and must be re-indexed. Checked in `dgrep/src/index/mod.rs`.
