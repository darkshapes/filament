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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SearchConfig;
    use tempfile::tempdir;

    fn config_with_index(index: IndexConfig) -> FilaConfig {
        FilaConfig {
            index,
            ..FilaConfig::default()
        }
    }

    #[test]
    fn flag_beats_config_for_model() {
        let cfg = config_with_index(IndexConfig {
            model: Some("bge-small".into()),
            enrich: false,
            ..IndexConfig::default()
        });
        let eff = resolve_index(Some("bge-small-q"), &cfg).expect("bge-small-q is valid");
        assert_eq!(eff.model, Some(ModelType::BGESmallENV15Q));
    }

    #[test]
    fn config_model_used_when_flag_absent() {
        let cfg = config_with_index(IndexConfig {
            model: Some("bge-small".into()),
            enrich: false,
            ..IndexConfig::default()
        });
        let eff = resolve_index(None, &cfg).expect("config model must resolve");
        assert_eq!(eff.model, Some(ModelType::BGESmallENV15));
    }

    #[test]
    fn absent_flag_and_config_yields_default() {
        let eff = resolve_index(None, &FilaConfig::default()).expect("defaults resolve");
        assert_eq!(eff.model, None);
        assert!(!eff.enrich);
    }

    #[test]
    fn config_enrich_flows_through() {
        let cfg = config_with_index(IndexConfig {
            model: None,
            enrich: true,
            ..IndexConfig::default()
        });
        let eff = resolve_index(None, &cfg).expect("defaults resolve");
        assert!(eff.enrich, "[index] enrich = true must reach the request");
    }

    #[test]
    fn config_max_file_size_flows_through() {
        let eff = resolve_index(None, &FilaConfig::default()).expect("defaults resolve");
        assert_eq!(eff.max_file_size_mb, 2);

        let cfg = config_with_index(IndexConfig {
            max_file_size_mb: 8,
            ..IndexConfig::default()
        });
        let eff = resolve_index(None, &cfg).expect("defaults resolve");
        assert_eq!(eff.max_file_size_mb, 8);
    }

    #[test]
    fn config_batch_knobs_flow_through() {
        let eff = resolve_index(None, &FilaConfig::default()).expect("defaults resolve");
        assert_eq!(eff.batch, dgrep::embed::BatchTuning::default());

        let cfg = config_with_index(IndexConfig {
            batching_size: Some(999),
            adaptive_batch_min: 8,
            adaptive_batch_factor: 3,
            ..IndexConfig::default()
        });
        let eff = resolve_index(None, &cfg).expect("defaults resolve");
        assert_eq!(
            eff.batch,
            dgrep::embed::BatchTuning {
                batching_size: Some(999),
                adaptive_batch_min: 8,
                adaptive_batch_factor: 3,
            }
        );
    }

    #[test]
    fn max_file_size_converts_mb_to_bytes() {
        // Regression: main.rs used to pass the raw MB value through as bytes,
        // making every file over 2 bytes "exceed the limit".
        assert_eq!(max_file_size_bytes(2), 2 * 1024 * 1024);
        assert_eq!(max_file_size_bytes(250), 250 * 1024 * 1024);
        let default_bytes = max_file_size_bytes(FilaConfig::default().index.max_file_size_mb);
        assert_eq!(default_bytes, dgrep::chunker::DEFAULT_MAX_FILE_SIZE);
    }

    #[test]
    fn unknown_model_is_hard_error() {
        let cfg = config_with_index(IndexConfig {
            model: Some("not-a-model".into()),
            enrich: false,
            ..IndexConfig::default()
        });
        let err = resolve_index(None, &cfg).expect_err("unknown config model must fail");
        assert!(
            format!("{err:#}").contains("not-a-model"),
            "error should name the offending model: {err:#}"
        );
    }

    #[test]
    fn search_config_flows_to_effective() {
        let cfg = FilaConfig {
            search: SearchConfig {
                max_results: 100,
                rerank: true,
                rerank_top: 25,
                rrf_k: 60.0,
                vector_only: true,
            },
            ..FilaConfig::default()
        };
        let mut req = SearchRequest::new("q");
        resolve_search(&cfg).apply(&mut req);
        assert_eq!(req.max_results, 100);
        assert!(req.rerank);
        assert_eq!(req.rerank_top, 25);
        assert_eq!(req.rrf_k, 60.0);
        assert!(req.vector_only);
    }

    #[test]
    fn search_defaults_match_builtin() {
        let eff = resolve_search(&FilaConfig::default());
        assert_eq!(eff.max_results, 25);
        assert_eq!(eff.rerank_top, 50);
        assert_eq!(eff.rrf_k, 20.0);
        assert!(!eff.rerank);
        assert!(!eff.vector_only);
    }

    #[test]
    fn search_model_flag_wins_over_config() {
        let cfg = config_with_index(IndexConfig {
            model: Some("bge-small".into()),
            enrich: false,
            ..IndexConfig::default()
        });
        let model =
            resolve_search_model(Some("bge-base"), &cfg.index).expect("flag wins over config");
        assert_eq!(model, Some(ModelType::BGEBaseENV15));
    }

    #[test]
    fn search_model_config_used_when_no_flag() {
        let cfg = config_with_index(IndexConfig {
            model: Some("bge-small".into()),
            enrich: false,
            ..IndexConfig::default()
        });
        let model = resolve_search_model(None, &cfg.index).expect("config model resolves");
        assert_eq!(model, Some(ModelType::BGESmallENV15));
    }

    #[test]
    fn search_model_all_absent_is_default() {
        let cfg = FilaConfig::default();
        let model = resolve_search_model(None, &cfg.index).expect("nothing specified");
        assert_eq!(model, None);
    }

    #[test]
    fn recorded_model_reads_metadata_short_name() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("metadata.json"),
            r#"{"model_short_name": "minilm-l6", "dimensions": 384}"#,
        )
        .unwrap();
        assert_eq!(
            recorded_index_model(dir.path()).as_deref(),
            Some("minilm-l6")
        );
    }

    #[test]
    fn recorded_model_missing_metadata_is_none() {
        let dir = tempdir().unwrap();
        assert_eq!(recorded_index_model(dir.path()), None);
    }

    #[test]
    fn recorded_model_unknown_name_is_none() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("metadata.json"),
            r#"{"model_short_name": "not-a-model"}"#,
        )
        .unwrap();
        assert_eq!(recorded_index_model(dir.path()), None);
    }
}
