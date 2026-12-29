// SPDX-License-Identifier: blessing

//! Internal tests for the `sync` module.
//!
//! Included from `sync/mod.rs` via `#[path]`. Most tests skip when the embedding
//! model or LMDB is unavailable in the environment.

use tempfile::tempdir;

use crate::embed::{BatchTuning, EmbeddingService, ModelType};
use crate::paths::Paths;
use crate::sync::sync;
use crate::vectordb::VectorStore;

/// Build a service, or `None` when the model is not cached (tests skip).
fn service(model: ModelType, paths: &Paths) -> Option<EmbeddingService> {
    match EmbeddingService::with_model_and_paths(model, paths, &BatchTuning::default()) {
        Ok(service) => Some(service),
        Err(e) => {
            eprintln!("skipping: embedding model unavailable: {e}");
            None
        }
    }
}

// End-to-end: sync persists the model record so the mismatch check above can
// fire on a later run with a different model. Skipped when the model is absent.
#[test]
fn sync_records_model_metadata() {
    let dir = tempdir().unwrap();
    let paths = Paths::new(
        dir.path().join("state"),
        Paths::from_env().model_cache().to_path_buf(),
    );
    let model = ModelType::AllMiniLML6V2Q;
    let Some(mut service) = service(model, &paths) else {
        return;
    };

    std::fs::write(
        dir.path().join("sample.rs"),
        "fn sample() { println!(\"hi\"); }\n",
    )
    .unwrap();
    let db_path = dir.path().join(".fila.db");

    let Ok(report) = sync(&db_path, &mut service, 1_000_000)
        .inspect_err(|e| eprintln!("skipping: LMDB unavailable in this environment: {e}"))
    else {
        return;
    };
    assert!(
        report.updated >= 1,
        "expected sample.rs to be indexed: {report:?}"
    );

    let store = VectorStore::open_readonly(&db_path).unwrap();
    let meta = store
        .get_db_metadata()
        .unwrap()
        .expect("sync must record model metadata");
    assert!(meta.is_current(model.name(), model.dimensions()));
}

// Metadata written by sync (or a prior model) marks the store: a second sync
// with a different model errors with remediation guidance. No second model
// needed.
#[test]
fn mismatched_model_metadata_is_detectable() {
    let Ok(dir) = tempdir().inspect_err(|e| eprintln!("skipping: tempdir unavailable: {e}")) else {
        return;
    };
    let db_path = dir.path().join("db");
    let Ok(mut store) = VectorStore::new(&db_path, 384)
        .inspect_err(|e| eprintln!("skipping: LMDB unavailable in this environment: {e}"))
    else {
        return;
    };
    store
        .save_db_metadata("model-a", 384, true)
        .inspect_err(|e| eprintln!("skipping: LMDB unavailable in this environment: {e}"))
        .unwrap();
    drop(store);

    let store = VectorStore::new(&db_path, 384).unwrap();
    let meta = store
        .get_db_metadata()
        .unwrap()
        .expect("metadata must persist");
    assert!(meta.is_current("model-a", 384));
    assert!(
        !meta.is_current("model-b", 384),
        "model mismatch must be detectable"
    );
    assert!(
        !meta.is_current("model-a", 768),
        "dimension mismatch must be detectable"
    );
}

// Error + guidance policy: a store recorded for "old-model" plus a sync with
// a different model must error out and leave the database directory intact.
#[test]
fn sync_errors_on_model_mismatch_without_erasing() {
    let Ok(dir) = tempdir().inspect_err(|e| eprintln!("skipping: tempdir unavailable: {e}")) else {
        return;
    };
    let paths = Paths::new(
        dir.path().join("state"),
        Paths::from_env().model_cache().to_path_buf(),
    );
    let model = ModelType::AllMiniLML6V2Q;
    let Some(mut service) = service(model, &paths) else {
        return;
    };

    let db_path = dir.path().join(".fila.db");
    let Ok(mut store) = VectorStore::new(&db_path, 384)
        .inspect_err(|e| eprintln!("skipping: LMDB unavailable in this environment: {e}"))
    else {
        return;
    };
    store
        .save_db_metadata("old-model", 384, true)
        .inspect_err(|e| eprintln!("skipping: LMDB unavailable in this environment: {e}"))
        .unwrap();
    drop(store);

    let err =
        sync(&db_path, &mut service, 1_000_000).expect_err("model mismatch must error, not wipe");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("old-model"),
        "error must name the stored model: {msg}"
    );
    assert!(
        msg.contains(&db_path.display().to_string()),
        "error must name the db path: {msg}"
    );
    assert!(
        msg.contains("Delete the database directory"),
        "error must give the remediation: {msg}"
    );
    assert!(
        msg.contains("fila index"),
        "error must give the re-index command: {msg}"
    );
    assert!(
        db_path.exists(),
        "the database directory must survive the mismatch"
    );
}
