// SPDX-License-Identifier: blessing
//! Parse entry points shared by all workspace consumers.
//!
//! A fresh `tree_sitter::Parser` is created per call on purpose: the grammar (the expensive
//! part) is a compiled-in static, and `Parser::new()` is cheap. Pooling can be added behind
//! these functions later if profiling demands it.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use thiserror::Error;
use tracing::debug;
use tree_sitter::Parser;

use crate::language::LanguageId;
use crate::parsed::ParsedTree;

/// Tuning knobs for a parse operation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParseOptions {
    /// Abort the parse after this duration. `None` (default) means no timeout.
    pub timeout: Option<Duration>,
    /// Reject sources/files larger than this many bytes. `None` (default) means no cap.
    pub max_file_size: Option<usize>,
}

impl ParseOptions {
    /// Options with no timeout and no size cap.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the parse timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Set the maximum source/file size in bytes.
    pub fn with_max_file_size(mut self, size: usize) -> Self {
        self.max_file_size = Some(size);
        self
    }
}

/// Parse error type shared by [`parse_source`] and [`parse_file`].
///
/// Note: variants carrying paths use display strings; consumers that need structured paths
/// (e.g. grahm's `ParserError`) keep those in their own error translation layer.
#[derive(Error, Debug)]
pub enum ParseError {
    #[error("file too large: {size} bytes exceeds limit of {max_size} bytes ({path})")]
    FileTooLarge {
        path: String,
        size: usize,
        max_size: usize,
    },

    #[error("failed to read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to configure parser for {language}: {reason}")]
    LanguageSetup { language: String, reason: String },

    /// Parse returned no tree: timeout expired, or the parser was cancelled.
    #[error("parse timed out or was cancelled ({path})")]
    Timeout { path: String },

    /// The grammar rejected the language setup.
    #[error("failed to set language {language}: {reason}")]
    SetLanguage { language: String, reason: String },
}

/// Parse an in-memory source string.
pub fn parse_source(
    source: &str,
    lang: LanguageId,
    opts: &ParseOptions,
) -> Result<ParsedTree, ParseError> {
    if let Some(max) = opts.max_file_size {
        if source.len() > max {
            return Err(ParseError::FileTooLarge {
                path: "<memory>".to_string(),
                size: source.len(),
                max_size: max,
            });
        }
    }

    let tree = run_parse(source, lang, opts, "<memory>")?;
    let has_errors = tree.root_node().has_error();

    Ok(ParsedTree::new(
        None,
        lang,
        source.to_string(),
        tree,
        has_errors,
    ))
}

/// Read a file from disk (lossy UTF-8 on invalid input) and parse it.
pub fn parse_file(
    path: &Path,
    lang: LanguageId,
    opts: &ParseOptions,
) -> Result<ParsedTree, ParseError> {
    let source = read_source(path, opts)?;
    let display = path.display().to_string();

    let tree = run_parse(&source, lang, opts, &display)?;
    let has_errors = tree.root_node().has_error();

    Ok(ParsedTree::new(
        Some(path.to_path_buf()),
        lang,
        source,
        tree,
        has_errors,
    ))
}

/// Read file content, enforcing the size cap and converting invalid UTF-8 lossily.
pub fn read_source(path: &Path, opts: &ParseOptions) -> Result<String, ParseError> {
    let io_err = |source: std::io::Error| ParseError::Io {
        path: path.display().to_string(),
        source,
    };

    let size = fs::metadata(path).map_err(io_err)?.len() as usize;
    if let Some(max) = opts.max_file_size {
        if size > max {
            return Err(ParseError::FileTooLarge {
                path: path.display().to_string(),
                size,
                max_size: max,
            });
        }
    }

    let raw = fs::read(path).map_err(io_err)?;
    Ok(match String::from_utf8(raw) {
        Ok(valid) => valid,
        Err(e) => {
            debug!(
                "File '{}' contains invalid UTF-8; converting lossily",
                path.display()
            );
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        }
    })
}

fn run_parse(
    source: &str,
    lang: LanguageId,
    opts: &ParseOptions,
    display_path: &str,
) -> Result<tree_sitter::Tree, ParseError> {
    let mut parser = Parser::new();
    let ts_lang = lang.grammar();
    parser
        .set_language(&ts_lang)
        .map_err(|e| ParseError::SetLanguage {
            language: lang.name().to_string(),
            reason: e.to_string(),
        })?;

    let tree = match opts.timeout {
        None => parser.parse(source, None),
        Some(timeout) => {
            let deadline = Instant::now() + timeout;
            let mut timed_out = false;
            // tree-sitter cancels the parse when the callback returns true; return false
            // to continue.
            let mut progress = |_state: &tree_sitter::ParseState| {
                if Instant::now() >= deadline {
                    timed_out = true;
                    return true; // cancel the parse
                }
                false // continue
            };
            let parse_opts = tree_sitter::ParseOptions::new().progress_callback(&mut progress);
            parser.parse_with_options(&mut |offset, _| &source[offset..], None, Some(parse_opts))
        }
    };

    tree.ok_or_else(|| ParseError::Timeout {
        path: display_path.to_string(),
    })
}
