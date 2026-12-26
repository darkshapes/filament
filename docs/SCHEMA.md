---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Consolidated schema versions and contracts across all filament artifacts
---

 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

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

<!-- BEGIN GENERATED: schema-versions | Auto-generated snippet. Do not edit between markers. -->

| Constant                            | Value                                                    | Description                                                                                                                                                                                                           |
| ----------------------------------- | -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `CONFIG_SCHEMA_VERSION`             | `"3.0"`                                                  | `fila.toml` schema version written by `FilaConfig::default`.                                                                                                                                                          |
| `DOCUMENT_SCHEMA_VERSION`           | `2`                                                      | Schema version of every `fila --format json` document (u32). Bump on any key-set change; `fila-cli/tests/contract.rs` is the enforcement. 2: `trace` renamed `impacted`/`dependencies` to `required_by`/`depends_on`. |
| `VECTOR_STORE_SCHEMA_VERSION`       | `2`                                                      | On-disk vector store schema version. Bumped to 2 when content hashing moved from raw SHA-256 to `fila-hash` domain-separated BLAKE3; stores with a lower version carry incompatible digests and must be re-indexed.   |
| `ARCHITECTURE_SCHEMA_VERSION`       | `"3.0"`                                                  | `ARCHITECTURE.json` document schema version.                                                                                                                                                                          |
| `REPOSITORY_REPORT_SCHEMA_VERSION`  | `"1.0"`                                                  | `RepositoryReport` document schema version.                                                                                                                                                                           |
| `GRAPH_EXPORT_SCHEMA_VERSION`       | `"1.0"`                                                  | `GraphExport` (`GRAHM_DEPENDENCY_GRAPH.json`) schema format version.                                                                                                                                                  |
| <!-- END GENERATED: schema-versions | Auto-generated snippet. Do not edit between markers. --> |
