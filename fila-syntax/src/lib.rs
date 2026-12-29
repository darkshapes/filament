// SPDX-License-Identifier: blessing
//! `fila-syntax`: the single tree-sitter integration point for the filament workspace.
//!
//! This crate is the only place that links against `tree-sitter` and the grammar crates.
//! Consumers (dgrep, grahm) keep their own language enums and analysis policy, map onto
//! [`LanguageId`], and call [`parse_source`] / [`parse_file`].

pub mod language;
pub mod parse;
pub mod parsed;
pub mod span;

pub use language::LanguageId;
pub use parse::{parse_file, parse_source, ParseError, ParseOptions};
pub use parsed::ParsedTree;
pub use span::SourceSpan;

// Re-exported so downstream crates need not depend on `tree-sitter` directly.
pub use tree_sitter::{Node, Tree};
