use anyhow::anyhow;
use anyhow::Result;
use axum::{
    extract::{Json, State},
    http::StatusCode,
    routing::{get, post},
    Router,
};
use colored::Colorize;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::RwLock;

use crate::chunker::SemanticChunker;
use crate::embed::{EmbeddingService, ModelType};
use crate::file::FileWalker;
use crate::index::get_search_db_paths;
use crate::paths::Paths;
use crate::vectordb::VectorStore;
use crate::watch::{FileEvent, FileWatcher};

#[allow(dead_code)]
/// Database entry with its metadata
struct DatabaseEntry {
    store: VectorStore,
    db_path: PathBuf,
    db_type: DatabaseType,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)]
enum DatabaseType {
    Local,
    Global,
}

impl DatabaseType {
    #[allow(dead_code)]
    fn name(&self) -> &str {
        match self {
            DatabaseType::Local => "Local",
            DatabaseType::Global => "Global",
        }
    }
}

/// Shared server state with multi-database support
struct ServerState {
    /// Primary (local) database - can be written to via file watching
    local_store: Option<RwLock<VectorStore>>,
    local_db_path: Option<PathBuf>,

    /// Global database - read-only for searching
    global_store: Option<RwLock<VectorStore>>,
    #[allow(dead_code)]
    global_db_path: Option<PathBuf>,

    /// Shared services
    embedding_service: Mutex<EmbeddingService>,
    chunker: Mutex<SemanticChunker>,

    /// Project root (for file watching)
    root: PathBuf,
}

impl ServerState {
    /// Search across all available databases
    async fn search_all(
        &self,
        query_embedding: &[f32],
        limit: usize,
    ) -> Result<Vec<crate::vectordb::SearchResult>> {
        let mut all_results = Vec::new();

        // Search local database
        if let Some(ref local_store) = self.local_store {
            let store = local_store.read().await;
            match store.search(query_embedding, limit) {
                Ok(mut results) => {
                    all_results.append(&mut results);
                }
                Err(e) => {
                    eprintln!("Warning: Local database search failed: {}", e);
                }
            }
        }

        // Search global database
        if let Some(ref global_store) = self.global_store {
            let store = global_store.read().await;
            match store.search(query_embedding, limit) {
                Ok(mut results) => {
                    all_results.append(&mut results);
                }
                Err(e) => {
                    eprintln!("Warning: Global database search failed: {}", e);
                }
            }
        }

        // Deduplicate results by (path, start_line, end_line) and keep highest score
        let mut seen: std::collections::HashMap<(String, usize, usize), usize> =
            std::collections::HashMap::new();
        let mut deduped_results: Vec<crate::vectordb::SearchResult> = Vec::new();

        for result in all_results {
            let key = (result.path.clone(), result.start_line, result.end_line);
            if let Some(&idx) = seen.get(&key) {
                // Already have this result, keep the one with higher score
                if result.score > deduped_results[idx].score {
                    deduped_results[idx] = result;
                }
            } else {
                seen.insert(key, deduped_results.len());
                deduped_results.push(result);
            }
        }

        // Sort by score and limit
        deduped_results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        deduped_results.truncate(limit);

        Ok(deduped_results)
    }

    /// Get combined statistics
    async fn get_combined_stats(&self) -> CombinedStats {
        let mut total_chunks = 0;
        let mut total_files = 0;
        let mut local_chunks = 0;
        let mut local_files = 0;
        let mut global_chunks = 0;
        let mut global_files = 0;

        if let Some(ref local_store) = self.local_store {
            let store = local_store.read().await;
            if let Ok(stats) = store.stats() {
                local_chunks = stats.total_chunks;
                local_files = stats.total_files;
                total_chunks += stats.total_chunks;
                total_files += stats.total_files;
            }
        }

        if let Some(ref global_store) = self.global_store {
            let store = global_store.read().await;
            if let Ok(stats) = store.stats() {
                global_chunks = stats.total_chunks;
                global_files = stats.total_files;
                total_chunks += stats.total_chunks;
                total_files += stats.total_files;
            }
        }

        CombinedStats {
            total_chunks,
            total_files,
            local_chunks,
            local_files,
            global_chunks,
            global_files,
        }
    }
}

struct CombinedStats {
    total_chunks: usize,
    total_files: usize,
    local_chunks: usize,
    local_files: usize,
    global_chunks: usize,
    global_files: usize,
}

/// Search request body
#[derive(Debug, Deserialize)]
struct SearchRequest {
    query: String,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    path: Option<String>,
}

fn default_limit() -> usize {
    25
}

/// Search response
#[derive(Debug, Serialize)]
struct SearchResponse {
    results: Vec<SearchResult>,
    query: String,
    took_ms: u64,
    databases_searched: usize,
}

#[derive(Debug, Serialize)]
struct SearchResult {
    path: String,
    content: String,
    start_line: usize,
    end_line: usize,
    kind: String,
    score: f32,
    database: String,
}

/// Health check response
#[derive(Debug, Serialize)]
struct HealthResponse {
    status: String,
    total_files: usize,
    total_chunks: usize,
    local_files: usize,
    local_chunks: usize,
    global_files: usize,
    global_chunks: usize,
    model: String,
    databases_available: usize,
}

/// Index status response
#[derive(Debug, Serialize)]
struct StatusResponse {
    total_files: usize,
    total_chunks: usize,
    local_files: usize,
    local_chunks: usize,
    global_files: usize,
    global_chunks: usize,
    model: String,
    dimensions: usize,
    databases_available: usize,
}

/// Run the background server with live file watching and dual-database support
///
/// Improvements over osgrep:
/// 1. Native Rust HTTP server (axum) - faster than Node.js
/// 2. Built-in file watching with native notify crate
/// 3. Two-level change detection (mtime + hash)
/// 4. Tracks chunk IDs for efficient incremental updates
/// 5. **Dual-database support**: Searches both local and global databases
pub async fn serve(paths: &Paths, port: u16, path: Option<PathBuf>) -> Result<()> {
    let root = path
        .clone()
        .unwrap_or_else(|| PathBuf::from("."))
        .canonicalize()?;

    println!("{}", " dgrep server".bright_cyan().bold());
    println!("{}", "=".repeat(60));
    println!(" Root: {}", root.display());
    println!(" Port: {}", port);

    // Get all available database paths
    let db_paths = get_search_db_paths(paths, path)?;

    if db_paths.is_empty() {
        println!("\n{}", "⛌ No databases found!".red());
        println!(
            "   Run {} or {} first",
            "fila index".bright_cyan(),
            "fila index --global".bright_cyan()
        );
        return Err(anyhow!("No databases found"));
    }

    // Identify local and global databases
    let mut local_db_path: Option<PathBuf> = None;
    let mut global_db_path: Option<PathBuf> = None;

    for db_path in db_paths {
        if crate::paths::is_local_db_path(&db_path) {
            local_db_path = Some(db_path);
        } else {
            global_db_path = Some(db_path);
        }
    }

    println!("\n{}", " Available Databases:".bright_green());
    if let Some(ref path) = local_db_path {
        println!("    Local:  {}", path.display());
    }
    if let Some(ref path) = global_db_path {
        println!("    Global: {}", path.display());
    }

    // Initialize embedding service
    let model_type = ModelType::default();
    println!("\n⧖ Loading embedding model...");
    let embedding_service = EmbeddingService::with_model_and_paths(model_type, paths)?;
    let dimensions = embedding_service.dimensions();
    println!("   Model: {} ({} dims)", model_type.name(), dimensions);

    // Load local database (if exists)
    let local_store = if let Some(ref local_path) = local_db_path {
        let mut store = VectorStore::new(local_path, dimensions)?;
        let stats = store.stats()?;

        if stats.total_chunks == 0 {
            println!(
                "\n{}",
                "⧖ Local database empty, performing initial index...".yellow()
            );
            store = initial_index(paths, root.clone(), local_path.clone(), model_type).await?;
        } else {
            println!(
                "   ✔ Local: {} chunks from {} files",
                stats.total_chunks, stats.total_files
            );
        }
        Some(store)
    } else {
        None
    };

    // Load global database (if exists)
    // If local exists, global is read-only for search
    // If local doesn't exist, global can be written to (for file watching)
    let global_store = if let Some(ref global_path) = global_db_path {
        match VectorStore::new(global_path, dimensions) {
            Ok(store) => {
                let stats = store.stats()?;

                // If no local database, we can watch and update the global one
                if local_db_path.is_none() {
                    if stats.total_chunks == 0 {
                        println!(
                            "\n{}",
                            "⧖ Global database empty, performing initial index...".yellow()
                        );
                        let store =
                            initial_index(paths, root.clone(), global_path.clone(), model_type)
                                .await?;
                        Some(store)
                    } else {
                        println!(
                            "   ✔ Global: {} chunks from {} files (writable)",
                            stats.total_chunks, stats.total_files
                        );
                        Some(store)
                    }
                } else {
                    // Local exists, global is read-only
                    println!(
                        "   ✔ Global: {} chunks from {} files (read-only)",
                        stats.total_chunks, stats.total_files
                    );
                    Some(store)
                }
            }
            Err(e) => {
                eprintln!("   ⟁  Could not load global database: {}", e);
                None
            }
        }
    } else {
        None
    };

    // Determine which database to use for file watching and how to set up the state
    // Priority: local > global
    let state = if local_store.is_some() {
        // We have a local database - use it as primary, global as secondary (read-only)
        Arc::new(ServerState {
            local_store: local_store.map(RwLock::new),
            local_db_path: local_db_path.clone(),
            global_store: global_store.map(RwLock::new),
            global_db_path,
            embedding_service: Mutex::new(embedding_service),
            chunker: Mutex::new(SemanticChunker::new(100, 2000, 10)),
            root: root.clone(),
        })
    } else if global_store.is_some() {
        // Only global database exists - use it as primary (writable)
        Arc::new(ServerState {
            local_store: global_store.map(RwLock::new),
            local_db_path: global_db_path,
            global_store: None,
            global_db_path: None,
            embedding_service: Mutex::new(embedding_service),
            chunker: Mutex::new(SemanticChunker::new(100, 2000, 10)),
            root: root.clone(),
        })
    } else {
        // No databases - shouldn't happen because we checked earlier
        return Err(anyhow!("No databases available"));
    };

    start_server(state, port, root).await
}

async fn initial_index(
    paths: &Paths,
    root: PathBuf,
    db_path: PathBuf,
    model_type: ModelType,
) -> Result<VectorStore> {
    // Clear existing database if any
    if db_path.exists() {
        std::fs::remove_dir_all(&db_path)?;
    }

    // File discovery
    let walker = FileWalker::new(root.clone());
    let (files, _stats) = walker.walk()?;
    println!("  Found {} files", files.len());

    if files.is_empty() {
        let mut store = VectorStore::new(&db_path, model_type.dimensions())?;
        store.save_db_metadata(model_type.name(), model_type.dimensions(), true)?;
        return Ok(store);
    }

    // Chunking
    let mut chunker = SemanticChunker::new(100, 2000, 10);
    let mut all_chunks = Vec::new();
    let mut file_chunks: HashMap<String, Vec<crate::chunker::Chunk>> = HashMap::new();

    for file in &files {
        let source_code = match std::fs::read_to_string(&file.path) {
            Ok(content) => content,
            Err(_) => continue,
        };
        let chunks = chunker.chunk_semantic(file.language, &file.path, &source_code)?;
        let path_str = file.path.to_string_lossy().to_string();
        file_chunks.insert(path_str, chunks.clone());
        all_chunks.extend(chunks);
    }
    println!("  Created {} chunks", all_chunks.len());

    // Embedding
    let mut embedding_service = EmbeddingService::with_model_and_paths(model_type, paths)?;
    let embedded_chunks = embedding_service.embed_chunks(all_chunks)?;
    println!("  Generated {} embeddings", embedded_chunks.len());

    // Storage
    let mut store = VectorStore::new(&db_path, model_type.dimensions())?;
    let chunk_ids = store.insert_chunks_with_ids(embedded_chunks)?;
    store.build_index()?;

    // Build file metadata
    let mut chunk_id_iter = chunk_ids.iter();
    for file in &files {
        let path_str = file.path.to_string_lossy().to_string();
        if let Some(chunks) = file_chunks.get(&path_str) {
            let ids: Vec<u32> = chunk_id_iter.by_ref().take(chunks.len()).copied().collect();
            store.update_file_metadata(&file.path, ids)?;
        }
    }
    store.save_db_metadata(model_type.name(), model_type.dimensions(), true)?;

    println!("  ✔ Initial index complete");

    Ok(store)
}

async fn start_server(state: Arc<ServerState>, port: u16, root: PathBuf) -> Result<()> {
    // Check if we have a writable database (local_store contains the primary/writable database)
    let has_writable_store = state.local_store.is_some();

    // Start file watcher in background (if we have a writable database)
    if has_writable_store {
        let watcher_state = state.clone();
        let watcher_root = root.clone();
        tokio::spawn(async move {
            if let Err(e) = run_file_watcher(watcher_state, watcher_root).await {
                eprintln!("File watcher error: {}", e);
            }
        });
    } else {
        println!(
            "\n{}",
            "  No writable database - file watching disabled".dimmed()
        );
    }

    // Build HTTP router
    let app = Router::new()
        .route("/health", get(health_handler))
        .route("/status", get(status_handler))
        .route("/search", post(search_handler))
        .with_state(state);

    let addr = format!("127.0.0.1:{}", port);
    println!("\n{}", " Server ready!".bright_green().bold());
    println!("  Health: http://{}/health", addr);
    println!("  Search: POST http://{}/search", addr);
    if has_writable_store {
        println!("\n{}", " Watching for file changes...".dimmed());
    }

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn run_file_watcher(state: Arc<ServerState>, root: PathBuf) -> Result<()> {
    let mut watcher = FileWatcher::new(root);
    watcher.start(300)?; // 300ms debounce

    loop {
        // Poll for events (non-blocking)
        let events = watcher.poll_events();

        if events.is_empty() {
            // No events - sleep to avoid busy-waiting and allow other tasks to run
            tokio::time::sleep(Duration::from_millis(500)).await;
            continue;
        }

        println!("\n📁 {} file change(s) detected", events.len());

        for event in events {
            match event {
                FileEvent::Modified(path) => {
                    // Skip directories
                    if path.is_dir() {
                        continue;
                    }
                    if let Err(e) = handle_file_modified(&state, &path).await {
                        eprintln!("  ⛌ Error processing {}: {}", path.display(), e);
                    }
                }
                FileEvent::Deleted(path) => {
                    // Skip directories
                    if path.is_dir() {
                        continue;
                    }
                    if let Err(e) = handle_file_deleted(&state, &path).await {
                        eprintln!("  ⛌ Error processing deletion {}: {}", path.display(), e);
                    }
                }
                FileEvent::Renamed(from, to) => {
                    // Skip directories
                    if from.is_dir() || to.is_dir() {
                        continue;
                    }
                    // Treat as delete + create
                    let _ = handle_file_deleted(&state, &from).await;
                    let _ = handle_file_modified(&state, &to).await;
                }
            }
        }

        // Rebuild index after changes (only for local database)
        if let Some(ref local_store) = state.local_store {
            let mut store = local_store.write().await;
            if !store.is_indexed() {
                println!("   Rebuilding local index...");
                store.build_index()?;
                println!("  ✔ Index updated");
            }
        }
    }
}

async fn handle_file_modified(state: &ServerState, path: &PathBuf) -> Result<()> {
    // Skip if path is a directory
    if path.is_dir() {
        return Ok(());
    }

    // Only handle files in local database
    let local_store = state
        .local_store
        .as_ref()
        .ok_or_else(|| anyhow!("No local database available"))?;

    // Check if file needs re-indexing
    let (needs_reindex, old_chunk_ids) = {
        let mut store = local_store.write().await;
        store.check_file_needs_reindex(path)?
    };

    if !needs_reindex {
        return Ok(());
    }

    println!("  Re-indexing: {}", path.display());

    // Delete old chunks if any
    if !old_chunk_ids.is_empty() {
        let mut store = local_store.write().await;
        store.delete_chunks(&old_chunk_ids)?;
    }

    // Read and chunk file
    let source_code = std::fs::read_to_string(path)?;
    let language = crate::file::Language::from_path(path);

    let chunks = {
        let mut chunker = state.chunker.lock().unwrap();
        chunker.chunk_semantic(language, path, &source_code)?
    };

    if chunks.is_empty() {
        // Update metadata with no chunks
        let mut store = local_store.write().await;
        store.update_file_metadata(path, vec![])?;
        return Ok(());
    }

    // Embed chunks
    let embedded_chunks = {
        let mut embedding_service = state.embedding_service.lock().unwrap();
        embedding_service.embed_chunks(chunks)?
    };

    // Insert into store
    let chunk_ids = {
        let mut store = local_store.write().await;
        store.insert_chunks_with_ids(embedded_chunks)?
    };

    // Update metadata
    let mut store = local_store.write().await;
    store.update_file_metadata(path, chunk_ids)?;

    Ok(())
}

async fn handle_file_deleted(state: &ServerState, path: &PathBuf) -> Result<()> {
    // Skip if path is a directory
    if path.is_dir() {
        return Ok(());
    }

    // Only handle files in local database
    let local_store = state
        .local_store
        .as_ref()
        .ok_or_else(|| anyhow!("No local database available"))?;

    let chunk_ids = {
        let mut store = local_store.write().await;
        store.remove_file_metadata(path)?
    };

    if let Some(chunk_ids) = chunk_ids {
        if !chunk_ids.is_empty() {
            println!(
                "    Removing: {} ({} chunks)",
                path.display(),
                chunk_ids.len()
            );
            let mut store = local_store.write().await;
            store.delete_chunks(&chunk_ids)?;
        }
    }

    Ok(())
}

// HTTP Handlers

async fn health_handler(State(state): State<Arc<ServerState>>) -> Json<HealthResponse> {
    let stats = state.get_combined_stats().await;

    let model_name = model_report(&state).await.0;

    let databases_available = (if state.local_store.is_some() { 1 } else { 0 })
        + (if state.global_store.is_some() { 1 } else { 0 });

    Json(HealthResponse {
        status: "ready".to_string(),
        total_files: stats.total_files,
        total_chunks: stats.total_chunks,
        local_files: stats.local_files,
        local_chunks: stats.local_chunks,
        global_files: stats.global_files,
        global_chunks: stats.global_chunks,
        model: model_name,
        databases_available,
    })
}

async fn status_handler(State(state): State<Arc<ServerState>>) -> Json<StatusResponse> {
    let stats = state.get_combined_stats().await;

    let (model_name, dimensions) = model_report(&state).await;

    let databases_available = (if state.local_store.is_some() { 1 } else { 0 })
        + (if state.global_store.is_some() { 1 } else { 0 });

    Json(StatusResponse {
        total_files: stats.total_files,
        total_chunks: stats.total_chunks,
        local_files: stats.local_files,
        local_chunks: stats.local_chunks,
        global_files: stats.global_files,
        global_chunks: stats.global_chunks,
        model: model_name,
        dimensions,
        databases_available,
    })
}

/// Model name/dims of the primary database as stored in LMDB, falling back
/// to the default model when no database is loaded.
async fn model_report(state: &ServerState) -> (String, usize) {
    if let Some(ref local_store) = state.local_store {
        let store = local_store.read().await;
        if let Ok(Some(meta)) = store.get_db_metadata() {
            return (meta.model_name, meta.dimensions);
        }
    }
    let model = ModelType::default();
    (model.name().to_string(), model.dimensions())
}

async fn search_handler(
    State(state): State<Arc<ServerState>>,
    Json(req): Json<SearchRequest>,
) -> Result<Json<SearchResponse>, (StatusCode, String)> {
    let start = std::time::Instant::now();

    // Embed query
    let query_embedding = {
        let mut embedding_service = state.embedding_service.lock().unwrap();
        embedding_service
            .embed_query(&req.query)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    };

    // Search across all databases
    let results = state
        .search_all(&query_embedding, req.limit)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let databases_searched = (if state.local_store.is_some() { 1 } else { 0 })
        + (if state.global_store.is_some() { 1 } else { 0 });

    // Convert to response format
    let search_results: Vec<SearchResult> = results
        .into_iter()
        .filter(|r| {
            // Filter by path if specified
            if let Some(ref path_filter) = req.path {
                r.path.contains(path_filter)
            } else {
                true
            }
        })
        .map(|r| {
            // Determine which database this result came from
            let database = if let Some(ref _local_path) = state.local_db_path {
                if r.path.starts_with(state.root.to_str().unwrap_or("")) {
                    "local".to_string()
                } else {
                    "global".to_string()
                }
            } else {
                "global".to_string()
            };

            // Make path relative to root
            let rel_path = r
                .path
                .strip_prefix(state.root.to_str().unwrap_or(""))
                .unwrap_or(&r.path)
                .trim_start_matches('/')
                .to_string();

            SearchResult {
                path: rel_path,
                content: truncate_content(&r.content, 200),
                start_line: r.start_line,
                end_line: r.end_line,
                kind: r.kind,
                score: r.score,
                database,
            }
        })
        .collect();

    let took_ms = start.elapsed().as_millis() as u64;

    Ok(Json(SearchResponse {
        results: search_results,
        query: req.query,
        took_ms,
        databases_searched,
    }))
}

fn truncate_content(content: &str, max_len: usize) -> String {
    if content.len() <= max_len {
        content.to_string()
    } else {
        format!("{}...", &content[..max_len])
    }
}
