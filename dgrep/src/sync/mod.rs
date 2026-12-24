//! Single incremental reindex implementation shared by the CLI search path and
//! the watch daemon: walk the project, re-embed changed files, drop deleted
//! ones, rebuild the arroy index once per batch.
//!
//! `index::index` keeps its own loop: it adds FTS updates, progress reporting,
//! and schema/prefix handling that this deliberately small routine lacks.

use std::path::Path;

use anyhow::Result;

use crate::chunker::SemanticChunker;
use crate::embed::{EmbeddingService, ModelType};
use crate::file::FileWalker;
use crate::paths::Paths;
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
/// Wipes the database first when its recorded model differs from `model`:
/// stored embeddings came from a different model/dimension set and cannot be
/// compared against new queries.
pub fn sync(
    db_path: &Path,
    model_type: ModelType,
    paths: &Paths,
    max_file_size: usize,
) -> Result<SyncReport> {
    let project_root = db_path.parent().unwrap_or(Path::new("."));
    let (files, _) = FileWalker::new(project_root.to_path_buf()).walk()?;

    let mut embedding_service = EmbeddingService::with_model_and_paths(model_type, paths)?;
    let mut chunker = SemanticChunker::new(100, 2000, 10).with_max_file_size(max_file_size);
    let mut store = VectorStore::new(db_path, model_type.dimensions())?;

    if let Some(meta) = store.get_db_metadata()? {
        if !meta.is_current(model_type.name(), model_type.dimensions()) {
            tracing::warn!(
                "model changed ({} -> {}); full re-index of {db_path:?}",
                meta.model_name,
                model_type.name()
            );
            drop(store);
            std::fs::remove_dir_all(db_path)?;
            store = VectorStore::new(db_path, model_type.dimensions())?;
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
    Ok(report)
}
