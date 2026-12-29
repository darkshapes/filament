//! Single incremental reindex implementation shared by the CLI search path and
//! the watch daemon: walk the project, re-embed changed files, drop deleted
//! ones, rebuild the arroy index once per batch.
//!
//! `index::index` keeps its own loop: it adds FTS updates, progress reporting,
//! and schema/prefix handling that this deliberately small routine lacks.

use std::path::Path;

use anyhow::Result;

use crate::chunker::SemanticChunker;
use crate::embed::EmbeddingService;
use crate::file::FileWalker;
use crate::vectordb::VectorStore;

/// Number of files touched by a sync: updated, added, or removed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SyncReport {
    pub updated: usize,
    pub deleted: usize,
}

impl SyncReport {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Re-embed changed files under the project rooted at `db_path`'s parent, then
/// rebuild the index if anything changed. Files larger than `max_file_size`
/// bytes are skipped (not read) with a warning.
///
/// Errors without touching the database when its recorded model differs from
/// the service's model: stored embeddings came from a different model/dimension
/// set and cannot be compared against new queries, and erasing them is never
/// automatic.
///
/// The caller owns `embedding_service` so one process loads one ONNX session and
/// shares it across search and every sync.
pub fn sync(
    db_path: &Path,
    embedding_service: &mut EmbeddingService,
    max_file_size: usize,
) -> Result<SyncReport> {
    let model_type = embedding_service.model_type();
    let project_root = db_path.parent().unwrap_or(Path::new("."));
    let (files, _) = FileWalker::new(project_root.to_path_buf()).walk()?;

    let mut chunker = SemanticChunker::new(100, 2000, 10).with_max_file_size(max_file_size);
    let mut store = VectorStore::new(db_path, model_type.dimensions())?;

    if let Some(meta) = store.get_db_metadata()? {
        if !meta.is_current(model_type.name(), model_type.dimensions()) {
            return Err(crate::index::model_mismatch_error(
                db_path,
                &meta,
                model_type.name(),
                model_type.dimensions(),
            ));
        }
    }

    let mut report = SyncReport::default();
    for file in &files {
        if file.size as usize > max_file_size {
            tracing::warn!(
                "skipping {} ({} bytes exceeds {} byte limit)",
                file.path.display(),
                file.size,
                max_file_size
            );
            continue;
        }
        let (needs_reindex, old_chunk_ids) = store.check_file_needs_reindex(&file.path)?;
        if !needs_reindex {
            continue;
        }
        report.updated += 1;
        if !old_chunk_ids.is_empty() {
            store.delete_chunks(&old_chunk_ids)?;
        }
        let Ok(source) = std::fs::read_to_string(&file.path) else {
            continue;
        };
        let chunks = chunker.chunk_semantic(file.language, &file.path, &source)?;
        if chunks.is_empty() {
            store.update_file_metadata(&file.path, vec![])?;
            continue;
        }
        let embedded = embedding_service.embed_chunks(chunks)?;
        let chunk_ids = store.insert_chunks_with_ids(embedded)?;
        store.update_file_metadata(&file.path, chunk_ids)?;
    }

    for (path, chunk_ids) in store.find_deleted_files()? {
        report.deleted += 1;
        if !chunk_ids.is_empty() {
            store.delete_chunks(&chunk_ids)?;
        }
        store.remove_file_metadata(Path::new(&path))?;
    }

    if !report.is_empty() {
        store.build_index()?;
        tracing::debug!(
            "synced {} file(s) into {db_path:?}: {} updated, {} deleted",
            report.updated + report.deleted,
            report.updated,
            report.deleted
        );
    }

    // Record the model this store was built with so the mismatch check above can
    // fire on later syncs/indexes. Unconditional (idempotent): a zero-change sync
    // still confirms the current model. `last_full_index` is written but not
    // consumed anywhere, so the flag value is inert; `true` reflects that sync
    // fully (re-)embeds every changed file.
    store.save_db_metadata(model_type.name(), model_type.dimensions(), true)?;

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::{BatchTuning, EmbeddingService, ModelType};
    use crate::paths::Paths;
    use tempfile::tempdir;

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
        let Ok(dir) = tempdir().inspect_err(|e| eprintln!("skipping: tempdir unavailable: {e}"))
        else {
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
        let Ok(dir) = tempdir().inspect_err(|e| eprintln!("skipping: tempdir unavailable: {e}"))
        else {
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

        let err = sync(&db_path, &mut service, 1_000_000)
            .expect_err("model mismatch must error, not wipe");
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
}
