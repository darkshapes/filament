//! Strongly typed error definitions for parsing operations.

use std::path::PathBuf;
use thiserror::Error;

use fila_syntax::ParseError;

/// Errors arising during source-code parsing and AST traversal.
#[derive(Error, Debug)]
pub enum ParserError {
    #[error("Language '{0}' is not supported for AST parsing")]
    UnsupportedLanguage(String),

    #[error("Tree-sitter language initialization failed for '{language}': {reason}")]
    LanguageConfigFailed { language: String, reason: String },

    #[error("File exceeds maximum parsing size limit ({size} bytes > {max_size} bytes): {path}")]
    FileTooLarge {
        path: PathBuf,
        size: usize,
        max_size: usize,
    },

    #[error("Failed to read source file '{path}': {source}")]
    IoError {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Encoding error in source file '{path}': {reason}")]
    EncodingError { path: PathBuf, reason: String },

    #[error("Parsing timed out or was cancelled for '{path}'")]
    TimeoutOrCancelled { path: PathBuf },

    #[error("Parse failed for '{path:?}': {reason}")]
    ParseFailed {
        path: Option<PathBuf>,
        reason: String,
    },

    #[error("Parser produced no AST output")]
    NoAstReturned,
}

impl ParserError {
    /// Translate a `fila-syntax` parse error. `path` is the file being parsed, when the parse
    /// was driven from disk; it is used for timeout errors, which carry only a display string
    /// in `ParseError`.
    pub(crate) fn from_parse(err: ParseError, path: Option<PathBuf>) -> Self {
        match err {
            ParseError::FileTooLarge {
                size, max_size, ..
            } => Self::FileTooLarge {
                path: path.unwrap_or_else(|| PathBuf::from("<memory>")),
                size,
                max_size,
            },
            ParseError::Io {
                path: p, source, ..
            } => Self::IoError {
                path: path.unwrap_or_else(|| PathBuf::from(p)),
                source,
            },
            ParseError::Timeout { .. } => Self::TimeoutOrCancelled {
                path: path.unwrap_or_else(|| PathBuf::from("<memory>")),
            },
            ParseError::SetLanguage { language, reason } | ParseError::LanguageSetup { language, reason } => {
                Self::LanguageConfigFailed { language, reason }
            }
        }
    }
}
