---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Consolidated schema versions and contracts across all filament artifacts
---

# Schema

## Versions and Contracts

All schema/version constants reside in [`fila_hash::schema`](../fila-hash/src/schema.rs),
the workspace's single source of truth. Crates reference these constants rather than
re-defining values. Incrementing a constant is a breaking component change and existing
artifacts relying on the schema constant must be regenerated.

## Overview

| Artifact               | Description                                                             | `schema_version` Mismatch Handling                                        |
| ---------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| `fila.toml`            | Project-wide configuration. [FILA-TOML.md](FILA-TOML.md)                | Warns, suggests `fila config init --force`, continues.                    |
| JSON Document          | Transient JSON products designed to be piped between commands.          | Fails, displays versions, requires producer re-run with identical builds. |
| ARCHITECTURE           | Inferred application architecture and deep code-intelligence            | Fails, also fails for empty allowlist is an error                         |
| Repository Report      | Broad repo inventory / scan summary: statistics, languages, frameworks, | Not consumed, no version check. Produced infallibly via `Result`          |
| Grahm dependency graph | Serialized dependency graph export                                      | Not consumed, no version check. Produced infallibly via `Result`          |
| Vector Store Database  | LMDB-backed vector store metadata                                       | Fails, incompatible digest, database must be re-indexed.                  |

> [!NOTE]
> In a JSON, `config_schema_version` (in `config show` output) reports the `fila.toml` schema version and is distinct from the document's own `schema_version`.

## Details

Version checks are performed on read by the consuming process.

| Artifact                    | Constant                           | Value | Type   | Producer                                | Path                               | Consumers        |
| --------------------------- | ---------------------------------- | ----- | ------ | --------------------------------------- | ---------------------------------- | ---------------- |
| fila.toml config            | `CONFIG_SCHEMA_VERSION`            | 3.0   | string | fila-cli::config                        | `fila-cli/src/config.rs`           | All CLI commands |
| JSON document               | `DOCUMENT_SCHEMA_VERSION`          | 1     | u32    | fila-cli::render, versioned()           | `fila-cli/src/render.rs`           | All CLI commands |
| ARCHITECTURE.json           | `ARCHITECTURE_SCHEMA_VERSION`      | 3.0   | string | grahm::architecture::ArchitectureReport | `grahm/src/architecture/types.rs`  | search           |
| RepositoryReport            | `REPOSITORY_REPORT_SCHEMA_VERSION` | 1.0   | string | grahm::analysis::aggregator             | `grahm/src/analysis/aggregator.rs` | N/A              |
| GRAHM_DEPENDENCY_GRAPH.json | `GRAPH_EXPORT_SCHEMA_VERSION`      | 1.0   | string | grahm::graph::export::GraphExport       | `grahm/src/graph/export.rs`        | N/A              |
| Vector Store Database       | `VECTOR_STORE_SCHEMA_VERSION`      | 2     | u32    | DbMetadata::current()                   | `dgrep/src/vectordb/types.rs`      | dgrep::index     |
