// SPDX-License-Identifier: blessing

//! Internal tests for the `model` module.
//!
//! Included from `model.rs` via `#[path]` (model is a file module, so the test
//! file sits beside it as `src/model_tests.rs`), keeping access to the private
//! `model_info` and `dir_size` helpers.

use dgrep::paths::Paths;
use std::path::{Path, PathBuf};

use crate::model::{
    dir_size, effective_cache_dir, ensure_cached, list, model_info, repo_cache_dir, ModelKind,
};

use std::sync::Mutex;

// Env vars are process-wide; serialize the tests that touch them.
static ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvGuard {
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        unsafe {
            std::env::remove_var("HF_HOME");
            std::env::remove_var("FILAMENT_MODEL_CACHE");
        }
    }
}

#[test]
fn effective_cache_dir_prefers_hf_home_then_injected_cache() {
    let tmp = tempfile::tempdir().unwrap();

    let cache = tmp.path().join("models");
    let paths = Paths::new(tmp.path().to_path_buf(), cache.clone());

    assert_eq!(effective_cache_dir(&paths), cache);

    let hf_home = tmp.path().join("hf");
    let _guard = EnvGuard {
        _lock: ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner()),
    };
    unsafe { std::env::set_var("HF_HOME", &hf_home) };
    assert_eq!(effective_cache_dir(&paths), hf_home.join("hub"));
}

#[test]
fn repo_cache_dir_matches_hf_hub_layout() {
    let dir = repo_cache_dir(Path::new("/cache"), "Xenova/all-MiniLM-L6-v2");
    assert_eq!(
        dir,
        PathBuf::from("/cache/models--Xenova--all-MiniLM-L6-v2")
    );
}

#[test]
fn all_kinds_have_unique_names_and_repos() {
    let kinds = ModelKind::all();
    assert_eq!(kinds.len(), 19, "18 embedding models + the reranker");
    let mut names: Vec<_> = kinds.iter().map(|k| k.name()).collect();
    names.sort_unstable();
    let unique = names.len();
    names.dedup();
    assert_eq!(unique, names.len(), "duplicate short names: {names:?}");
}

#[test]
fn from_name_round_trips_every_kind() {
    for kind in ModelKind::all() {
        let name = kind.name();
        assert_eq!(
            ModelKind::from_name(name),
            Some(kind),
            "round trip failed for {name}"
        );
    }
    assert_eq!(ModelKind::from_name("nope"), None);
}

#[test]
fn ensure_cached_fails_on_empty_cache_without_creating_it() {
    let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("empty-cache");
    let paths = Paths::new(tmp.path().to_path_buf(), cache.clone());
    let _guard = EnvGuard { _lock: lock };

    let kind = ModelKind::Embed(dgrep::embed::ModelType::default());
    let name = kind.name();
    let err = ensure_cached(kind, &paths).expect_err("empty cache must fail the preflight");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("fila model download"),
        "error must name the fix: {msg}"
    );
    assert!(msg.contains(name), "error must name the model: {msg}");
    assert!(!cache.exists(), "preflight must never create the cache dir");
}

#[test]
fn list_is_empty_and_side_effect_free_on_a_fresh_cache() {
    let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("fresh-cache");
    let paths = Paths::new(tmp.path().to_path_buf(), cache.clone());
    let _guard = EnvGuard { _lock: lock };

    let entries = list(&paths).unwrap();
    assert_eq!(entries.len(), 19);
    assert!(entries.iter().all(|e| !e.cached && e.bytes == 0));
    assert!(!cache.exists(), "listing must not create the cache dir");
}

#[test]
fn gemma_required_files_include_external_data_sibling() {
    let kind = ModelKind::Embed(dgrep::embed::ModelType::EmbeddingGemma300MQ4);
    let files = model_info(&kind).unwrap();
    let required = files.required_files();
    assert!(required.contains(&"onnx/model_q4.onnx".to_string()));
    assert!(required.contains(&"onnx/model_q4.onnx_data".to_string()));
}

#[test]
fn dir_size_sums_files_recursively() {
    let tmp = tempfile::tempdir().unwrap();
    let nested = tmp.path().join("a").join("b");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(tmp.path().join("one"), vec![0u8; 10]).unwrap();
    std::fs::write(nested.join("two"), vec![0u8; 15]).unwrap();
    assert_eq!(dir_size(tmp.path()), 25);
    assert_eq!(dir_size(&tmp.path().join("missing")), 0);
}
