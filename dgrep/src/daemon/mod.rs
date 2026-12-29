//! File-watching daemon: incrementally updates the semantic index as files change.
//!
//! Picks a single writable database (local if present, else global), debounces
//! filesystem events, then batch-applies them via [`crate::sync`]. The store is
//! only held open for the duration of a sync, so other processes can index or
//! search between batches. The embedding service is built once, before the loop:
//! every batch reuses that one ONNX session.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use colored::Colorize;

use crate::chunker::DEFAULT_MAX_FILE_SIZE;
use crate::database::DatabaseManager;
use crate::embed::EmbeddingService;
use crate::info_print;
use crate::paths::Paths;
use crate::sync;
use crate::vectordb::VectorStore;
use crate::watch::{FileEvent, FileWatcher};

/// Run the watch daemon over the project at `path` (default: cwd).
///
/// `watching` flips to true once the filesystem watcher is active; callers
/// that need to know when edits will be observed should poll it.
pub async fn run_with_signal(
    paths: &Paths,
    path: Option<PathBuf>,
    watching: Arc<AtomicBool>,
) -> Result<()> {
    let root = path
        .clone()
        .unwrap_or_else(|| PathBuf::from("."))
        .canonicalize()?;

    info_print!("{}", " dgrep watch daemon".bright_cyan().bold());
    info_print!("{}", "=".repeat(60));
    info_print!(" Root: {}", root.display());

    let manager = DatabaseManager::load(paths, path)?;
    manager.print_info();

    // Local wins as the watch target; a watch-only daemon writes to one store.
    let db = if manager.has_local() {
        manager.local_database()
    } else {
        manager.databases().first()
    }
    .ok_or_else(|| anyhow!("No databases available"))?;

    let db_path = db.path.clone();
    let model_type = manager.model_type();
    let dimensions = manager.dimensions();

    // Startup guard only; the watch loop syncs via its own short-lived store.
    let stats = VectorStore::new(&db_path, dimensions)?.as_read().stats()?;

    if stats.total_chunks == 0 {
        return Err(anyhow!(
            "Database {} is empty; run `fila index` first",
            db_path.display()
        ));
    }

    info_print!(
        "   {} chunks from {} files",
        stats.total_chunks,
        stats.total_files
    );

    // One session for the daemon's whole life; sync only borrows it.
    let mut embedding_service = EmbeddingService::with_model(model_type)?;

    info_print!("\n{}", " Watching for file changes...".dimmed());
    watch_loop(db_path, root, &mut embedding_service, watching).await
}

/// Run the watch daemon over the project at `path` (default: cwd).
pub async fn run(paths: &Paths, path: Option<PathBuf>) -> Result<()> {
    run_with_signal(paths, path, Arc::new(AtomicBool::new(false))).await
}

async fn watch_loop(
    db_path: PathBuf,
    root: PathBuf,
    embedding_service: &mut EmbeddingService,
    watching: Arc<AtomicBool>,
) -> Result<()> {
    let mut watcher = FileWatcher::new(root);
    watcher.start(300)?; // 300ms debounce
    watching.store(true, Ordering::SeqCst);

    loop {
        // Poll for events (non-blocking)
        let events = watcher.poll_events();

        if events.is_empty() {
            // No events - sleep to avoid busy-waiting and allow other tasks to run
            tokio::time::sleep(Duration::from_millis(500)).await;
            continue;
        }

        info_print!("\n📁 {} file change(s) detected", events.len());

        // Batch semantics: apply event notifications, then let the shared sync
        // routine decide what actually changed (by content hash) and reindex.
        for event in events {
            match event {
                FileEvent::Modified(path) => info_print!("  Modified: {}", path.display()),
                FileEvent::Deleted(path) => info_print!("  Deleted: {}", path.display()),
                FileEvent::Renamed(from, to) => {
                    info_print!("  Renamed: {} -> {}", from.display(), to.display())
                }
            }
        }

        match sync::sync(&db_path, embedding_service, DEFAULT_MAX_FILE_SIZE) {
            Ok(report) if !report.is_empty() => {
                info_print!(
                    "   Index updated ({} changed, {} deleted)",
                    report.updated,
                    report.deleted
                );
            }
            Ok(_) => info_print!("   Already up to date"),
            Err(e) => eprintln!("  Sync failed: {e}"),
        }
    }
}
