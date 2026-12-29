//! Full-text search module using Tantivy
//!
//! Provides BM25-based full-text search to complement vector similarity search.
//! Used in hybrid search mode with RRF (Reciprocal Rank Fusion).

mod tantivy_store;

#[cfg(test)]
#[path = "../../tests/internal/fts_tests.rs"]
mod tests;

pub use tantivy_store::{FtsResult, FtsStore};
