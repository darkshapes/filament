//! Architecture and Dependency Graph subsystem powered by petgraph.
//!
//! Provides deterministic representation of software components (files, modules, symbols, routes, packages)
//! and their structural relationships (imports, containment, calls, routing).
//!
//! Includes cycle detection, topological sorting, blast radius analysis, and JSON serialization.

pub mod builder;
pub mod calls;
pub mod engine;
pub mod export;
pub mod types;

// Tests live in a `#[path]`-included file so this module stays under the
// repo's 200-line source-file budget.
#[cfg(test)]
#[path = "../../tests/internal/graph_tests.rs"]
mod tests;

// Convenient re-exports
pub use builder::{normalize_file_id, GraphBuilder};
pub use calls::emit_calls_edges;
pub use engine::{default_traversal_kinds, ArchitectureGraph, BlastRadiusReport};
pub use export::{CentralNodeExport, GraphEdgeExport, GraphExport, GraphNodeExport, GraphSummary};
pub use types::{EdgeKind, EdgeKindParseError, GraphEdge, GraphNode, NodeKind};
