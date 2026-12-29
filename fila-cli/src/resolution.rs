// SPDX-License-Identifier: blessing
//! Effective settings for `index`/`search`: CLI flag > `fila.toml` > built-in default.
//!
//! The libs stay flag/API-driven; fila-cli resolves the merged view here and
//! populates `IndexRequest`/`SearchRequest` from it. The CLI args are parsed as
//! `Option`/non-`Option` plain fields (no clap `default_value`), so "flag
//! absent" is distinguishable from "flag equals the default".
//!
//! Model precedence for search: flag > `[index] model` > the index's recorded
//! model (metadata.json) > built-in default. A requested model that disagrees
//! with the index's recorded model queries a different embedding space;
//! `dgrep::search` warns on stderr when that happens (the recorded model
//! still wins when nothing was explicitly requested).

use anyhow::{anyhow, Result};

use crate::dgrep::SearchRequest;
use ::dgrep::embed::BatchTuning;
use ::dgrep::embed::ModelType;

use crate::config::{FilaConfig, IndexConfig};

#[cfg(test)]
#[path = "../tests/internal/resolution_tests.rs"]
mod tests;

/// Resolved `[index]` settings for one `index` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveIndex {
    /// Resolved embedding model; `None` means the built-in default.
    pub model: Option<ModelType>,
    /// Feed grahm symbol context into chunks before embedding.
    pub enrich: bool,
    /// Files larger than this many MB are skipped during index/sync.
    pub max_file_size_mb: u64,
    /// Batch-size knobs for the embedding service (`DGREP_BATCH_SIZE` still wins).
    pub batch: BatchTuning,
}

/// Convert a config `[index] max_file_size_mb` to the byte limit that
/// `SearchRequest`/`IndexRequest` carry (dgrep works in bytes).
pub fn max_file_size_bytes(max_file_size_mb: u64) -> usize {
    max_file_size_mb.saturating_mul(1024 * 1024) as usize
}

/// Resolved `[search]` retrieval settings for one `search` run.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveSearch {
    /// Maximum total results.
    pub max_results: usize,
    /// Enable neural reranking (slower, more accurate).
    pub rerank: bool,
    /// Number of top results to rerank.
    pub rerank_top: usize,
    /// RRF k parameter for score fusion.
    pub rrf_k: f32,
    /// Use vector-only search (disable hybrid FTS).
    pub vector_only: bool,
}

impl EffectiveSearch {
    /// Apply the resolved settings to a search request carrying presentation
    /// fields (`query`, `per_file`, `sync`, `path`, `filter_path`).
    pub fn apply(&self, req: &mut SearchRequest) {
        req.max_results = self.max_results;
        req.rerank = self.rerank;
        req.rerank_top = self.rerank_top;
        req.rrf_k = self.rrf_k;
        req.vector_only = self.vector_only;
    }
}

/// Resolve index settings: `--model` flag > `[index] model` > default;
/// `enrich` comes from `[index]` alone (a per-invocation `--enrich` would be
/// exactly the drift this config pins against).
pub fn resolve_index(args_model: Option<&str>, config: &FilaConfig) -> Result<EffectiveIndex> {
    let model = match args_model.or(config.index.model.as_deref()) {
        Some(name) => Some(parse_model(name)?),
        None => None,
    };
    Ok(EffectiveIndex {
        model,
        enrich: config.index.enrich,
        max_file_size_mb: config.index.max_file_size_mb,
        batch: batch_tuning(&config.index),
    })
}

/// `[index]` batch knobs into the dgrep `BatchTuning` the embedder consumes.
pub fn batch_tuning(index: &IndexConfig) -> BatchTuning {
    BatchTuning {
        batching_size: index.batching_size,
        adaptive_batch_min: index.adaptive_batch_min,
        adaptive_batch_factor: index.adaptive_batch_factor,
    }
}

/// Resolve search tuning from `[search]`; every field already carries its
/// built-in default when the section is absent.
pub fn resolve_search(config: &FilaConfig) -> EffectiveSearch {
    let s = &config.search;
    EffectiveSearch {
        max_results: s.max_results,
        rerank: s.rerank,
        rerank_top: s.rerank_top,
        rrf_k: s.rrf_k,
        vector_only: s.vector_only,
    }
}

/// Resolve the search model: `--model` flag > `[index] model` > default.
/// When nothing is specified, `None` lets the search layer fall back to the
/// index's own recorded model.
pub fn resolve_search_model(
    args_model: Option<&str>,
    index: &IndexConfig,
) -> Result<Option<ModelType>> {
    match args_model.or(index.model.as_deref()) {
        Some(name) => parse_model(name).map(Some),
        None => Ok(None),
    }
}

/// The model a store was built with, per its `metadata.json`; `None` when the
/// store has no metadata or carries an unparseable model name.
pub fn recorded_index_model(db_path: &std::path::Path) -> Option<String> {
    let content = std::fs::read_to_string(db_path.join("metadata.json")).ok()?;
    let json = serde_json::from_str::<serde_json::Value>(&content).ok()?;
    let name = json.get("model_short_name")?.as_str()?;
    ModelType::parse(name).map(|m| m.short_name().to_string())
}

fn parse_model(name: &str) -> Result<ModelType> {
    ModelType::parse(name).ok_or_else(|| {
        let valid: Vec<&str> = ModelType::all().iter().map(|m| m.name()).collect();
        anyhow!("unknown model '{name}'; valid models: {}", valid.join(", "))
    })
}
