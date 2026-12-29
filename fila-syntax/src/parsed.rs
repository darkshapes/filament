// SPDX-License-Identifier: blessing
//! Wrapper around a parsed tree-sitter tree plus the source it was parsed from.

use std::path::{Path, PathBuf};

use tree_sitter::{Node, Tree};

use crate::language::LanguageId;
use crate::span::SourceSpan;

/// Result of parsing a source file or text buffer into a tree-sitter AST.
pub struct ParsedTree {
    path: Option<PathBuf>,
    language: LanguageId,
    source: String,
    tree: Tree,
    has_errors: bool,
}

impl ParsedTree {
    /// Wrap a parsed tree. `has_errors` is normally taken from the tree root; the parser sets it
    /// explicitly so callers can override after inspecting the tree.
    pub(crate) fn new(
        path: Option<PathBuf>,
        language: LanguageId,
        source: String,
        tree: Tree,
        has_errors: bool,
    ) -> Self {
        Self {
            path,
            language,
            source,
            tree,
            has_errors,
        }
    }

    /// Consume the wrapper and return the underlying tree, dropping the retained source text.
    /// Callers that keep the source (or their own node-text indexing) alongside the tree use
    /// this to avoid holding the text twice.
    pub fn into_tree(self) -> Tree {
        self.tree
    }

    /// File path if the source was loaded from disk.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Path as a displayable string, or `"<memory>"` for in-memory sources.
    pub fn path_display(&self) -> String {
        self.path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "<memory>".to_string())
    }

    /// Language this source was parsed as.
    pub fn language(&self) -> LanguageId {
        self.language
    }

    /// The original source text.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The concrete syntax tree.
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// Root node of the syntax tree.
    pub fn root_node(&self) -> Node<'_> {
        self.tree.root_node()
    }

    /// Whether ERROR/MISSING nodes were detected during parsing.
    pub fn has_errors(&self) -> bool {
        self.has_errors
    }

    /// UTF-8 text slice corresponding to a node; empty string when out of bounds.
    pub fn node_text<'a>(&'a self, node: &Node) -> &'a str {
        self.node_text_at(node.start_byte(), node.end_byte())
    }

    /// UTF-8 text for a raw byte range; empty string when the range is outside the source.
    pub fn node_text_at(&self, start: usize, end: usize) -> &str {
        if end <= self.source.len() && start <= end {
            &self.source[start..end]
        } else {
            ""
        }
    }

    /// Coordinate span of a node.
    pub fn node_span(&self, node: &Node) -> SourceSpan {
        SourceSpan::from_node(node)
    }

    /// Total line count of the source.
    pub fn line_count(&self) -> usize {
        if self.source.is_empty() {
            return 0;
        }
        self.source.lines().count()
    }

    /// Byte length of the source.
    pub fn byte_len(&self) -> usize {
        self.source.len()
    }
}

impl std::fmt::Debug for ParsedTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParsedTree")
            .field("path", &self.path)
            .field("language", &self.language)
            .field("source_len", &self.source.len())
            .field("has_errors", &self.has_errors)
            .finish()
    }
}
