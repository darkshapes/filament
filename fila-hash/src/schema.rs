// SPDX-License-Identifier: blessing
//! Shared schema/version constants for the filament workspace.
//!
//! Every version constant that appears in more than one crate (or that
//! defines a cross-crate contract) is defined here so there is a single
//! source of truth. Crates reference these constants rather than
//! re-defining values.

/// `fila.toml` schema version written by `FilaConfig::default`.
pub const CONFIG_SCHEMA_VERSION: &str = "3.0";

/// Schema version of every `fila --format json` document (u32). Bump on any
/// key-set change; `fila-cli/tests/contract.rs` is the enforcement.
/// 2: `trace` renamed `impacted`/`dependencies` to `required_by`/`depends_on`.
/// 3: `trace` node `via` entries became `{kind, depth}` objects.
/// 4: `trace` folded into `search --blast`; the search document carries
/// `seeds`/`required_by`/`depends_on` and the standalone trace document is gone.
/// 5: the report document carries a `config` section (the effective `fila.toml`
/// with per-key sources), matching the trailing `Index Statistics` section.
/// 6: the index stats section carries `model` (the embedding model the
/// database was built with), shown by `index show` and the report.
pub const DOCUMENT_SCHEMA_VERSION: u32 = 6;

/// On-disk vector store schema version. Bumped to 2 when content hashing
/// moved from raw SHA-256 to `fila-hash` domain-separated BLAKE3; stores
/// with a lower version carry incompatible digests and must be re-indexed.
pub const VECTOR_STORE_SCHEMA_VERSION: u32 = 2;

/// `ARCHITECTURE.json` document schema version.
pub const ARCHITECTURE_SCHEMA_VERSION: &str = "3.0";

/// `RepositoryReport` document schema version.
pub const REPOSITORY_REPORT_SCHEMA_VERSION: &str = "1.0";

/// `GraphExport` (`GRAHM_DEPENDENCY_GRAPH.json`) schema format version.
pub const GRAPH_EXPORT_SCHEMA_VERSION: &str = "1.0";
