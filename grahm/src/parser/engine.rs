//! Concrete Tree-sitter parsing engine implementation.
//!
//! All grammar loading and tree-sitter calls are delegated to `fila-syntax`; this module only
//! translates between grahm's types (`SupportedLanguage`, `ParserConfig`, `ParserError`) and
//! the shared parse API.

use std::path::Path;
use std::time::Duration;
use tracing::warn;

use fila_syntax::{parse_file, parse_source, LanguageId, ParseOptions};

use super::config::ParserConfig;
use super::error::ParserError;
use super::language::SupportedLanguage;
use super::parsed::ParsedSource;

/// Trait defining the syntax parsing contract for BRAHM.
pub trait LanguageParser: Send + Sync {
    /// Parse raw source code string using the specified language and configuration.
    fn parse_source(
        &self,
        source: &str,
        lang: SupportedLanguage,
        config: &ParserConfig,
    ) -> Result<ParsedSource, ParserError>;

    /// Read and parse a file from disk with optional explicit language override.
    fn parse_file(
        &self,
        path: &Path,
        lang: Option<SupportedLanguage>,
        config: &ParserConfig,
    ) -> Result<ParsedSource, ParserError>;
}

/// Core Tree-sitter based syntax analysis engine.
#[derive(Debug, Default, Clone)]
pub struct TreeSitterEngine;

impl TreeSitterEngine {
    /// Create a new `TreeSitterEngine`.
    pub fn new() -> Self {
        Self
    }

    /// Read file content safely, verifying file size and encoding.
    pub fn read_file_safely(path: &Path, config: &ParserConfig) -> Result<String, ParserError> {
        let opts = parse_options(config);
        fila_syntax::parse::read_source(path, &opts)
            .map_err(|e| ParserError::from_parse(e, Some(path.to_path_buf())))
    }
}

impl LanguageParser for TreeSitterEngine {
    fn parse_source(
        &self,
        source: &str,
        lang: SupportedLanguage,
        config: &ParserConfig,
    ) -> Result<ParsedSource, ParserError> {
        let parsed =
            parse_source(source, lang.language_id(), &parse_options(config))
        .map_err(|e| ParserError::from_parse(e, None))?;

        if parsed.has_errors() && !config.allow_partial_parse {
            return Err(ParserError::ParseFailed {
                path: None,
                reason: "Syntax contains errors and allow_partial_parse is disabled".to_string(),
            });
        }

        let source = if config.preserve_source {
            parsed.source().to_string()
        } else {
            String::new()
        };

        Ok(ParsedSource::new(None, lang, source, parsed.into_tree()))
    }

    fn parse_file(
        &self,
        path: &Path,
        lang: Option<SupportedLanguage>,
        config: &ParserConfig,
    ) -> Result<ParsedSource, ParserError> {
        let language = match lang {
            Some(l) => l,
            None => {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or_default();
                SupportedLanguage::from_extension(ext).ok_or_else(|| {
                    ParserError::UnsupportedLanguage(format!(
                        "No supported language mapping for file '{}' (ext: '{}')",
                        path.display(),
                        ext
                    ))
                })?
            }
        };

        let parsed = parse_file(path, language.language_id(), &parse_options(config))
            .map_err(|e| ParserError::from_parse(e, Some(path.to_path_buf())))?;

        if parsed.has_errors() {
            if !config.allow_partial_parse {
                return Err(ParserError::ParseFailed {
                    path: Some(path.to_path_buf()),
                    reason: "File contains syntax errors and partial parsing is disabled"
                        .to_string(),
                });
            }
            warn!(
                "Syntax errors detected while parsing '{}' ({})",
                path.display(),
                language
            );
        }

        Ok(ParsedSource::new(
            Some(path.to_path_buf()),
            language,
            parsed.source().to_string(),
            parsed.into_tree(),
        ))
    }
}

/// Translate grahm's parser configuration into `fila-syntax` parse options.
fn parse_options(config: &ParserConfig) -> ParseOptions {
    let mut opts = ParseOptions::new().with_max_file_size(config.max_file_size);
    if let Some(micros) = config.timeout_micros {
        opts = opts.with_timeout(Duration::from_micros(micros));
    }
    opts
}

impl From<LanguageId> for SupportedLanguage {
    fn from(lang: LanguageId) -> Self {
        match lang {
            LanguageId::Rust => Self::Rust,
            LanguageId::JavaScript => Self::JavaScript,
            LanguageId::TypeScript => Self::TypeScript,
            LanguageId::Tsx => Self::Tsx,
            LanguageId::Python => Self::Python,
            LanguageId::Go => Self::Go,
            LanguageId::Java => Self::Java,
            LanguageId::C => Self::C,
            LanguageId::Cpp => Self::Cpp,
            // Not reachable from `SupportedLanguage`; the inverse mapping in
            // `SupportedLanguage::language_id()` is exhaustive.
            _ => unreachable!("LanguageId variant outside grahm's supported set"),
        }
    }
}