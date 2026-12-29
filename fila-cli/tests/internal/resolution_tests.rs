// SPDX-License-Identifier: blessing

//! Internal tests for the `resolution` module.
//!
//! Included from `resolution.rs` via `#[path]` (resolution is a file module, so the
//! test file sits beside it as `src/resolution_tests.rs`).

use tempfile::tempdir;

use crate::config::{FilaConfig, IndexConfig, SearchConfig};
use crate::dgrep::SearchRequest;
use crate::resolution::{
    max_file_size_bytes, recorded_index_model, resolve_index, resolve_search, resolve_search_model,
};
use dgrep::embed::ModelType;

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
    let model = resolve_search_model(Some("bge-base"), &cfg.index).expect("flag wins over config");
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
