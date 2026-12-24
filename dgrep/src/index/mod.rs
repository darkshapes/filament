use anyhow::Result;
use colored::Colorize;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::chunker::SemanticChunker;
use crate::database::DatabaseManager;
use crate::embed::progress;
use crate::embed::{EmbeddingService, ModelType};
use crate::file::FileWalker;
use crate::fts::FtsStore;
use crate::output::is_verbose;
use crate::paths::Paths;
use crate::vectordb::{VectorStore, SCHEMA_VERSION};

/// Build the error returned when an existing database cannot serve the
/// requested model. Policy: never erase automatically — name the database,
/// both models, and the exact remediation.
pub fn model_mismatch_error(
    db_path: &Path,
    stored: &crate::vectordb::DbMetadata,
    wanted_model: &str,
    wanted_dims: usize,
) -> anyhow::Error {
    anyhow::anyhow!(
        "database {} built with model '{}' ({} dims). \
         requested model is '{}' ({} dims). Embeddings from different \
         models are not comparable. Re-index with \
         `fila index init --force` to fix.",
        db_path.display(),
        stored.model_name,
        stored.dimensions,
        wanted_model,
        wanted_dims
    )
}

/// Build the error returned when an existing database predates the current
/// schema. Policy: never erase automatically — name the database, both schema
/// versions, and the exact remediation.
pub fn schema_mismatch_error(db_path: &Path, stored_version: u32) -> anyhow::Error {
    anyhow::anyhow!(
        "database {} uses schema v{} but current schema is v{}; stored \
         records are incompatible. Re-index with \
         `fila index init --force` to fix.",
        db_path.display(),
        stored_version,
        SCHEMA_VERSION
    )
}

/// Get the database path for indexing
fn get_index_db_path(paths: &Paths, path: Option<PathBuf>, global: bool) -> Result<PathBuf> {
    let project_path = path.unwrap_or_else(|| PathBuf::from("."));
    let canonical_path = project_path.canonicalize()?;

    if global {
        // Global mode: shared store root, one directory per canonical repo hash
        let db_path = paths.global_db_path(&canonical_path);
        std::fs::create_dir_all(paths.global_stores_root())?;
        migrate_legacy_global_store(paths, canonical_path.as_path(), db_path.as_path());

        // Save project mapping for later reference
        save_project_mapping(paths, &canonical_path, &db_path)?;

        Ok(db_path)
    } else {
        // Local mode: use project directory
        Ok(crate::paths::local_db_path(&canonical_path))
    }
}

/// Test entry point: run the legacy-store migration for `canonical_repo`.
#[doc(hidden)]
pub fn migrate_legacy_global_store_for_test(paths: &Paths, canonical_repo: &Path) {
    let db_path = paths.global_db_path(canonical_repo);
    let _ = std::fs::create_dir_all(paths.global_stores_root());
    migrate_legacy_global_store(paths, canonical_repo, &db_path);
}

/// Rename a global store created under the pre-`fila-hash` directory naming
/// scheme to the current name. The old scheme hashed the canonical repo path
/// with `DefaultHasher` (unstable across Rust versions), so its directory can
/// only be identified via the mapping file; when the old directory cannot be
/// found, the fresh store at `new_path` is simply created by the caller.
fn migrate_legacy_global_store(paths: &Paths, canonical_repo: &Path, new_path: &Path) {
    if new_path.exists() {
        return;
    }

    let Ok(content) = std::fs::read_to_string(paths.mapping_file()) else {
        return;
    };
    let Ok(mappings) = serde_json::from_str::<std::collections::HashMap<String, String>>(&content)
    else {
        return;
    };

    // The mapping is keyed by repo path; match on the canonicalized form.
    let legacy = mappings
        .get(&canonical_repo.to_string_lossy().to_string())
        .map(PathBuf::from);
    let Some(legacy) = legacy else { return };

    // Never adopt a path outside the stores root, and never adopt the
    // current-scheme path itself.
    let under_stores_root = legacy
        .parent()
        .is_some_and(|parent| parent == paths.global_stores_root());
    if !under_stores_root || legacy == new_path || !legacy.exists() {
        return;
    }

    match std::fs::rename(&legacy, new_path) {
        Ok(()) => println!(
            "{} Migrated global store {} -> {} (store-hash scheme update)",
            "⧖".bright_cyan(),
            legacy.display(),
            new_path.display()
        ),
        Err(e) => eprintln!(
            "{}",
            format!(
                "⟁  Warning: could not migrate legacy store {}: {}",
                legacy.display(),
                e
            )
            .yellow()
        ),
    }
}

/// Get all database paths to search (local + global)
pub fn get_search_db_paths(paths: &Paths, path: Option<PathBuf>) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();

    let project_path = path.unwrap_or_else(|| PathBuf::from("."));
    let canonical_path = project_path.canonicalize()?;

    // 1. Check local database
    let local_db = crate::paths::local_db_path(&canonical_path);
    if local_db.exists() {
        found.push(local_db);
    }

    // 2. Check global database
    let global_db = paths.global_db_path(&canonical_path);
    if global_db.exists() {
        found.push(global_db);
    }

    Ok(found)
}

/// Save project -> database mapping
fn save_project_mapping(paths: &Paths, project_path: &Path, db_path: &Path) -> Result<()> {
    let mapping_file = paths.mapping_file();
    std::fs::create_dir_all(mapping_file.parent().unwrap_or_else(|| Path::new(".")))?;

    // Load existing mappings
    let mut mappings: std::collections::HashMap<String, String> = if mapping_file.exists() {
        serde_json::from_str(&std::fs::read_to_string(&mapping_file)?)?
    } else {
        std::collections::HashMap::new()
    };

    // Add new mapping
    mappings.insert(
        project_path.to_string_lossy().to_string(),
        db_path.to_string_lossy().to_string(),
    );

    // Write back
    std::fs::write(&mapping_file, serde_json::to_string_pretty(&mappings)?)?;

    Ok(())
}

/// Find databases for a project by name (searches in projects.json)
fn find_project_databases(paths: &Paths, project_name: &str) -> Result<Vec<PathBuf>> {
    let mapping_file = paths.mapping_file();

    if !mapping_file.exists() {
        return Ok(Vec::new());
    }

    let content = std::fs::read_to_string(&mapping_file)?;
    let mappings: std::collections::HashMap<String, String> = serde_json::from_str(&content)?;

    let mut found_paths = Vec::new();

    // Search for matching project (by name or full path)
    for (project_path, db_path_str) in mappings {
        // Match by full path or by directory name
        let matches = project_path.contains(project_name)
            || PathBuf::from(&project_path)
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.contains(project_name))
                .unwrap_or(false);

        if matches {
            let db_path = PathBuf::from(&db_path_str);
            if db_path.exists() {
                found_paths.push(db_path);
            }

            // Also check for local database at project path
            let project_pb = PathBuf::from(&project_path);
            if project_pb.exists() {
                let local_db = crate::paths::local_db_path(&project_pb);
                if local_db.exists() {
                    found_paths.push(local_db);
                }
            }
        }
    }

    Ok(found_paths)
}

/// Remove a project from the projects.json mapping
/// Remove entries from projects.json for deleted database paths
fn cleanup_project_mappings(paths: &Paths, deleted_db_paths: &[PathBuf]) -> Result<()> {
    let mapping_file = paths.mapping_file();

    if !mapping_file.exists() {
        return Ok(());
    }

    let content = std::fs::read_to_string(&mapping_file)?;
    let mut mappings: std::collections::HashMap<String, String> = serde_json::from_str(&content)?;

    // Remove entries where the database path matches any deleted path
    let original_len = mappings.len();
    mappings.retain(|_project_path, db_path_str| {
        let db_path = PathBuf::from(db_path_str.as_str());
        // Keep entries that DON'T match any deleted path
        !deleted_db_paths.iter().any(|deleted| deleted == &db_path)
    });

    // Only write back if we actually removed something
    if mappings.len() < original_len {
        std::fs::write(&mapping_file, serde_json::to_string_pretty(&mappings)?)?;
    }

    Ok(())
}

/// Index a repository
pub async fn index(
    paths: &Paths,
    path: Option<PathBuf>,
    dry_run: bool,
    _force: bool,
    global: bool,
    model: Option<ModelType>,
    max_file_size: usize,
) -> Result<()> {
    let project_path = path.clone().unwrap_or_else(|| PathBuf::from("."));
    let canonical_path = project_path.canonicalize()?;

    // Check for existing databases (local and global)
    let local_db_path = crate::paths::local_db_path(&canonical_path);
    let global_db_path = paths.global_db_path(&canonical_path);

    let local_exists = local_db_path.exists();
    let global_exists = global_db_path.exists();

    // Enforce exclusivity: can't have both local AND global
    if local_exists && global_exists {
        println!("\n{}", "⟁  Both local and global databases exist!".yellow());
        println!("   Local:  {}", local_db_path.display());
        println!("   Global: {}", global_db_path.display());
        println!(
            "\n{}",
            "Please run 'dgrep clear' first to choose which one to keep".bright_yellow()
        );
        return Err(anyhow::anyhow!(
            "Cannot have both local and global databases"
        ));
    }

    // If user requests global but local exists, error
    if global && local_exists {
        println!("\n{}", "⟁  Local database already exists!".yellow());
        println!("   Local: {}", local_db_path.display());
        println!(
            "\n{}",
            "Cannot create global database when local exists.".yellow()
        );
        println!(
            "   Run {} first to remove local database",
            "dgrep clear".bright_cyan()
        );
        return Err(anyhow::anyhow!("Local database already exists"));
    }

    // If user requests local but global exists, error
    if !global && global_exists {
        println!("\n{}", "⟁  Global database already exists!".yellow());
        println!("   Global: {}", global_db_path.display());
        println!(
            "\n{}",
            "Cannot create local database when global exists.".yellow()
        );
        println!(
            "   • Use {} to update the global database, or",
            "fila index --global".bright_cyan()
        );
        println!(
            "   • Run {} first to remove global database",
            "dgrep clear --global".bright_cyan()
        );
        return Err(anyhow::anyhow!("Global database already exists"));
    }

    let db_path = get_index_db_path(paths, Some(canonical_path.clone()), global)?;
    let model_type = model.unwrap_or_default();

    println!("{}", " dgrep indexer".bright_cyan().bold());
    println!(" Project: {}", project_path.display());
    println!(" Database: {}", db_path.display());
    if global {
        println!(" Mode: Global (shared across workspaces)");
    } else {
        println!(" Mode: Local (project-specific)");
    }
    println!(
        " Model: {} ({} dims)",
        model_type.name(),
        model_type.dimensions()
    );

    if dry_run {
        println!("\n{}", " DRY RUN MODE".bright_yellow());
    }

    // Check if this is incremental or full index
    let is_incremental = db_path.exists();

    if is_incremental {
        println!("⧖ Mode: Incremental (updating existing database)");
    } else {
        println!("🆕 Mode: Full (creating new database)");
    }

    // Phase 1: File Discovery
    println!("\n{}", "Phase 1: File Discovery".bright_cyan());
    println!("{}", "-".repeat(60));

    let start = Instant::now();
    let walker = FileWalker::new(project_path.clone());
    let (files, stats) = walker.walk()?;
    let discovery_duration = start.elapsed();

    println!(
        "Found {} indexable files in {:?}",
        files.len(),
        discovery_duration
    );
    println!("   Total files scanned: {}", stats.total_files);
    println!("   Binary/skipped: {}", stats.skipped_binary);
    println!("   Total size: {:.2} MB", stats.total_size_mb());

    if files.is_empty() {
        println!("\n{}", "No files to index!".yellow());
        return Ok(());
    }

    if dry_run {
        println!("\n{}", "Dry run complete!".green());
        return Ok(());
    }

    // Open or create database
    let mut store = VectorStore::new(&db_path, model_type.dimensions())?;

    // Check database metadata for model/schema changes. Policy: error out with
    // remediation guidance; never erase the database automatically. Nothing has
    // been written yet at this point, so the early return is clean.
    if is_incremental {
        if let Some(db_meta) = store.get_db_metadata()? {
            if !db_meta.is_current(model_type.name(), model_type.dimensions()) {
                return Err(model_mismatch_error(
                    &db_path,
                    &db_meta,
                    model_type.name(),
                    model_type.dimensions(),
                ));
            }
            if db_meta.version < SCHEMA_VERSION {
                // Legacy hash scheme (pre-`fila-hash`): stored digests are
                // incompatible, but erasure requires explicit user action.
                return Err(schema_mismatch_error(&db_path, db_meta.version));
            }
        }
    }

    // Determine which files need indexing
    let mut files_to_index = Vec::new();
    let mut files_to_delete = Vec::new();
    let mut unchanged_count = 0;

    if is_incremental {
        println!("\n{}", " Checking for changes...".bright_cyan());

        // Check each discovered file
        for file in &files {
            match store.check_file_needs_reindex(&file.path) {
                Ok((needs_reindex, old_chunk_ids)) => {
                    if needs_reindex {
                        files_to_index.push((file.clone(), old_chunk_ids));
                    } else {
                        unchanged_count += 1;
                    }
                }
                Err(_) => {
                    // Error checking file, index it
                    files_to_index.push((file.clone(), vec![]));
                }
            }
        }

        // Find deleted files
        let deleted = store.find_deleted_files()?;
        for (path, chunk_ids) in deleted {
            files_to_delete.push((PathBuf::from(path), chunk_ids));
        }

        println!("    Status:");
        println!("      Unchanged: {}", unchanged_count);
        println!("      Changed/New: {}", files_to_index.len());
        println!("      Deleted: {}", files_to_delete.len());

        if files_to_index.is_empty() && files_to_delete.is_empty() {
            println!(
                "\n{}",
                "Database up to date. No changes detected.".green()
            );
            return Ok(());
        }
    } else {
        // Full index - all files need indexing
        files_to_index = files.iter().map(|f| (f.clone(), vec![])).collect();
    }

    // Phase 2: Semantic Chunking
    println!("\n{}", "Phase 2: Semantic Chunking".bright_cyan());
    println!("{}", "-".repeat(60));

    let start = Instant::now();
    let mut chunker = SemanticChunker::new(100, 2000, 10).with_max_file_size(max_file_size);
    let mut all_chunks = Vec::new();

    // Verbose runs keep plain per-file output; otherwise one shared bar.
    if !is_verbose() {
        progress::start(files_to_index.len() as u64);
    }

    let mut skipped_utf8 = 0;
    let mut skipped_oversized = 0;
    for (file, _old_chunk_ids) in &files_to_index {
        if is_verbose() {
            println!("   Chunking {}", file.path.display());
        } else {
            let name = file.path.file_name().unwrap().to_string_lossy();
            progress::set_message(name.into_owned());
        }

        // Skip oversized files before reading them into memory.
        if file.size as usize > max_file_size {
            skipped_oversized += 1;
            progress::inc(1);
            continue;
        }

        // Skip files that aren't valid UTF-8
        let source_code = match std::fs::read_to_string(&file.path) {
            Ok(content) => content,
            Err(_) => {
                skipped_utf8 += 1;
                progress::inc(1);
                continue;
            }
        };

        let chunks = chunker.chunk_semantic(file.language, &file.path, &source_code)?;
        all_chunks.extend(chunks);

        progress::inc(1);
    }

    if !is_verbose() {
        progress::finish("Done!");
        progress::stop();
    }

    if skipped_utf8 > 0 {
        println!("   ⟁  Skipped {} files (invalid UTF-8)", skipped_utf8);
    }
    if skipped_oversized > 0 {
        println!(
            "   ⟁  Skipped {} files (exceeds {} byte limit)",
            skipped_oversized, max_file_size
        );
    }

    let chunking_duration = start.elapsed();

    println!(
        "Success. Created {} chunks in {:?}",
        all_chunks.len(),
        chunking_duration
    );

    // Phase 3: Embedding Generation
    println!("\n{}", "Phase 3: Embedding Generation".bright_cyan());
    println!("{}", "-".repeat(60));

    let start = Instant::now();
    println!("⧖ Initializing embedding model...");

    let mut embedding_service = EmbeddingService::with_model_and_paths(model_type, paths)?;
    println!(
        "Model loaded: {} ({} dims)",
        embedding_service.model_name(),
        embedding_service.dimensions()
    );

    let embedded_chunks = if all_chunks.is_empty() {
        vec![]
    } else {
        println!(
            "\n⧖ Generating embeddings for {} chunks...",
            all_chunks.len()
        );
        let chunks = embedding_service.embed_chunks(all_chunks)?;
        println!(
            "Generated {} embeddings in {:?}",
            chunks.len(),
            start.elapsed()
        );
        println!(
            "   Average: {:?} per chunk",
            start.elapsed() / chunks.len() as u32
        );

        // Show cache stats
        let cache_stats = embedding_service.cache_stats();
        println!("   Cache hit rate: {:.1}%", cache_stats.hit_rate() * 100.0);

        chunks
    };
    let embedding_duration = start.elapsed();

    // Phase 4: Vector Storage
    println!("\n{}", "Phase 4: Vector Storage".bright_cyan());
    println!("{}", "-".repeat(60));

    let start = Instant::now();

    // Database already opened earlier - just print status
    if !is_incremental {
        println!("Database ready (newly created)");
    }

    // Delete old chunks from changed/deleted files
    if is_incremental {
        let mut chunks_to_delete = Vec::new();

        // Collect chunks from changed files
        for (_file, old_chunk_ids) in &files_to_index {
            chunks_to_delete.extend(old_chunk_ids);
        }

        // Collect chunks from deleted files
        for (_path, old_chunk_ids) in &files_to_delete {
            chunks_to_delete.extend(old_chunk_ids);
        }

        if !chunks_to_delete.is_empty() {
            println!("\n  Deleting {} old chunks...", chunks_to_delete.len());
            store.delete_chunks(&chunks_to_delete)?;
            println!("Old chunks deleted");
        }
    }

    // Insert new chunks
    let chunk_ids = if !embedded_chunks.is_empty() {
        println!("\n⧖ Inserting {} chunks...", embedded_chunks.len());
        let ids = store.insert_chunks_with_ids(embedded_chunks.clone())?;
        println!("Inserted {} chunks into vector store", ids.len());
        ids
    } else {
        vec![]
    };

    println!("\n⧖ Building vector index...");
    store.build_index()?;

    // Phase 4b: FTS Index
    println!("\n⧖ Updating full-text search index...");
    let mut fts_store = FtsStore::new(&db_path)?;

    // Delete old FTS entries
    if is_incremental {
        let mut fts_chunks_to_delete: Vec<u32> = Vec::new();
        for (_file, old_chunk_ids) in &files_to_index {
            fts_chunks_to_delete.extend(old_chunk_ids);
        }
        for (_path, old_chunk_ids) in &files_to_delete {
            fts_chunks_to_delete.extend(old_chunk_ids);
        }

        if !fts_chunks_to_delete.is_empty() {
            for chunk_id in fts_chunks_to_delete {
                let _ = fts_store.delete_chunk(chunk_id);
            }
            // Commit deletions before adding new entries
            fts_store.commit()?;
        }
    }

    // Add new FTS entries
    for (chunk, chunk_id) in embedded_chunks.iter().zip(chunk_ids.iter()) {
        fts_store.add_chunk(
            *chunk_id,
            &chunk.chunk.content,
            &chunk.chunk.path,
            chunk.chunk.signature.as_deref(),
            &format!("{:?}", chunk.chunk.kind),
            &chunk.chunk.string_literals,
        )?;
    }
    fts_store.commit()?;

    let fts_stats = fts_store.stats()?;
    println!(
        "FTS index updated ({} documents)",
        fts_stats.num_documents
    );

    let storage_duration = start.elapsed();

    println!("Index updated in {:?}", storage_duration);

    // Update file metadata in VectorStore
    println!("\n⧖ Updating file metadata...");

    // Group chunks by file
    use std::collections::HashMap;
    let mut file_chunks: HashMap<PathBuf, Vec<u32>> = HashMap::new();

    for (i, chunk) in embedded_chunks.iter().enumerate() {
        let path = PathBuf::from(&chunk.chunk.path);
        file_chunks.entry(path).or_default().push(chunk_ids[i]);
    }

    // Update metadata for changed files
    for (file, _) in &files_to_index {
        let chunk_ids_for_file = file_chunks.get(&file.path).cloned().unwrap_or_default();
        store.update_file_metadata(&file.path, chunk_ids_for_file)?;
    }

    // Remove metadata for deleted files
    for (path, _) in &files_to_delete {
        store.remove_file_metadata(path)?;
    }

    // Save database metadata
    store.save_db_metadata(
        embedding_service.model_name(),
        embedding_service.dimensions(),
        !is_incremental, // mark_full_index only on first index
    )?;

    println!("File metadata saved");

    // Save model metadata (for backwards compatibility with tools that read metadata.json)
    // On incremental runs, unchanged chunks keep their old embeddings, so carry the
    // previous prefix version forward (missing = 0, i.e. built before prefixes existed).
    let prefix_version = if is_incremental {
        std::fs::read_to_string(db_path.join("metadata.json"))
            .ok()
            .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
            .and_then(|j| j.get("prefix_version").and_then(|v| v.as_u64()))
            .unwrap_or(0)
    } else {
        crate::embed::PREFIX_VERSION
    };
    let metadata = serde_json::json!({
        "prefix_version": prefix_version,
        "model_short_name": embedding_service.model_short_name(),
        "model_name": embedding_service.model_name(),
        "dimensions": embedding_service.dimensions(),
        "indexed_at": chrono::Utc::now().to_rfc3339(),
    });
    std::fs::write(
        db_path.join("metadata.json"),
        serde_json::to_string_pretty(&metadata)?,
    )?;
    println!("Metadata saved");

    // Show final stats
    let db_stats = store.stats()?;
    println!("\n{}", " Final Statistics".bright_green().bold());
    println!("{}", "=".repeat(60));
    println!("   Total chunks: {}", db_stats.total_chunks);
    println!("   Total files: {}", db_stats.total_files);
    println!(
        "   Indexed: {}",
        if db_stats.indexed {
            "✔ Yes"
        } else {
            "⛌ No"
        }
    );
    println!("   Dimensions: {}", db_stats.dimensions);

    // Calculate database size
    let mut total_size = 0u64;
    for entry in std::fs::read_dir(&db_path)? {
        let entry = entry?;
        total_size += entry.metadata()?.len();
    }
    println!(
        "   Database size: {:.2} MB",
        total_size as f64 / (1024.0 * 1024.0)
    );

    // Total time
    let total_duration =
        discovery_duration + chunking_duration + embedding_duration + storage_duration;
    println!("\n{}", "  Timing Breakdown".bright_green());
    println!("{}", "-".repeat(60));
    println!("   File discovery:      {:?}", discovery_duration);
    println!("   Semantic chunking:   {:?}", chunking_duration);
    println!("   Embedding generation:{:?}", embedding_duration);
    println!("   Vector storage:      {:?}", storage_duration);
    println!(
        "   {}",
        format!("Total:               {:?}", total_duration).bold()
    );

    println!("\n{}", " Indexing complete!".bright_green().bold());
    println!(
        "   Run {} to search your codebase",
        "fila search <query>".bright_cyan()
    );

    Ok(())
}

/// List all indexed repositories
pub async fn list(paths: &Paths) -> Result<()> {
    println!("{}", " Indexed Repositories".bright_cyan().bold());
    println!("{}", "=".repeat(60));

    // Check current directory
    let current_dir = std::env::current_dir()?;
    let db_paths = get_search_db_paths(paths, Some(current_dir.clone()))?;

    if db_paths.is_empty() {
        println!("\n{}", "No databases found for current directory".yellow());
    } else {
        println!("\n{}", "Current Directory:".bright_green());
        for db_path in &db_paths {
            let db_type = if crate::paths::is_local_db_path(db_path) {
                "Local"
            } else {
                "Global"
            };
            println!("\n   {} Database:", db_type);
            print_repo_stats(&current_dir, db_path)?;
        }
    }

    // List all global databases
    let mapping_file = paths.mapping_file();
    if mapping_file.exists() {
        if let Ok(content) = std::fs::read_to_string(&mapping_file) {
            if let Ok(mappings) =
                serde_json::from_str::<std::collections::HashMap<String, String>>(&content)
            {
                if !mappings.is_empty() {
                    println!("\n{}", "All Global Databases:".bright_green());
                    for (project, db) in mappings {
                        println!("\n    {}", project);
                        if let Ok(db_path) = PathBuf::from(&db).canonicalize() {
                            print_repo_stats(&PathBuf::from(&project), &db_path)?;
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

/// Show statistics about the vector database - REFACTORED to use DatabaseManager
pub async fn stats(paths: &Paths, path: Option<PathBuf>) -> Result<()> {
    // Load all databases using DatabaseManager
    let db_manager = match DatabaseManager::load(paths, path) {
        Ok(manager) => manager,
        Err(_) => {
            println!("{}", "⛌ No database found!".red());
            println!(
                "   Run {} or {} first",
                "fila index".bright_cyan(),
                "fila index --global".bright_cyan()
            );
            return Ok(());
        }
    };

    // Show database info
    db_manager.print_info();
    println!();

    // Get combined statistics
    let combined = db_manager.combined_stats()?;

    // Print combined statistics
    println!("{}", " Combined Statistics".bright_cyan().bold());
    println!("{}", "=".repeat(60));
    println!("\n{}", "Overall:".bright_green());
    println!("   Total chunks: {}", combined.total_chunks);
    println!("   Total files: {}", combined.total_files);
    println!(
        "   Indexed: {}",
        if combined.indexed {
            "✔ Yes"
        } else {
            "⛌ No"
        }
    );
    println!("   Dimensions: {}", combined.dimensions);

    // Show breakdown if both databases exist
    if db_manager.database_count() > 1 {
        println!("\n{}", "Breakdown:".bright_green());
        if combined.local_chunks > 0 {
            println!(
                "    Local:  {} chunks from {} files",
                combined.local_chunks, combined.local_files
            );
        }
        if combined.global_chunks > 0 {
            println!(
                "    Global: {} chunks from {} files",
                combined.global_chunks, combined.global_files
            );
        }
    }

    // Calculate total database size
    let mut total_size = 0u64;
    for db_path in db_manager.database_paths() {
        for entry in std::fs::read_dir(db_path)? {
            let entry = entry?;
            total_size += entry.metadata()?.len();
        }
    }

    println!("\n{}", "Storage:".bright_green());
    println!(
        "   Total database size: {:.2} MB",
        total_size as f64 / (1024.0 * 1024.0)
    );
    if combined.total_chunks > 0 {
        println!(
            "   Average per chunk: {:.2} KB",
            (total_size as f64 / combined.total_chunks as f64) / 1024.0
        );
    }

    Ok(())
}

/// Clear the vector database
pub async fn clear(
    paths: &Paths,
    path: Option<PathBuf>,
    yes: bool,
    project: Option<String>,
) -> Result<()> {
    let db_paths = if let Some(project_name) = &project {
        // Look up project in projects.json
        find_project_databases(paths, project_name)?
    } else {
        // Use current directory
        get_search_db_paths(paths, path)?
    };

    if db_paths.is_empty() {
        println!("{}", "⛌ No database found!".red());
        if let Some(proj) = &project {
            println!("   Project '{}' not found in global registry", proj);
            println!(
                "   Run {} to see all indexed projects",
                "dgrep list".bright_cyan()
            );
        }
        return Ok(());
    }

    println!("{}", "  Clear Database".bright_yellow().bold());
    println!("{}", "=".repeat(60));

    for db_path in &db_paths {
        let db_type = if crate::paths::is_local_db_path(db_path) {
            "Local"
        } else {
            "Global"
        };
        println!(" {} Database: {}", db_type, db_path.display());
    }

    if !yes {
        println!(
            "\n{}",
            "⟁  This will delete all indexed data from these databases!".yellow()
        );
        print!("Are you sure? (y/N): ");
        use std::io::{self, Write};
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;

        if !input.trim().eq_ignore_ascii_case("y") {
            println!("{}", "Cancelled.".dimmed());
            return Ok(());
        }
    }

    // Track which paths we're deleting for cleanup
    let mut deleted_global_dbs = Vec::new();

    for db_path in db_paths {
        let db_type = if crate::paths::is_local_db_path(&db_path) {
            "Local"
        } else {
            "Global"
        };
        println!("\n⧖ Removing {} database...", db_type);

        // Track global databases for projects.json cleanup
        if !crate::paths::is_local_db_path(&db_path) {
            deleted_global_dbs.push(db_path.clone());
        }

        std::fs::remove_dir_all(&db_path)?;
        println!("{}", format!("{} database cleared!", db_type).green());
    }

    // Clean up projects.json for any deleted global databases
    if !deleted_global_dbs.is_empty() {
        if let Err(e) = cleanup_project_mappings(paths, &deleted_global_dbs) {
            eprintln!(
                "{}",
                format!("⟁  Warning: Could not clean up projects.json: {}", e).yellow()
            );
        } else {
            println!("\nCleaned up global registry");
        }
    }

    // If we cleared by project name, also show a message
    if project.is_some() {
        // Already cleaned up above
    }

    Ok(())
}

/// Helper to print repository stats
fn print_repo_stats(_repo_path: &Path, db_path: &Path) -> Result<()> {
    // Try to load stats
    match VectorStore::new(db_path, 384) {
        Ok(store) => match store.stats() {
            Ok(stats) => {
                println!(
                    "      {} chunks in {} files",
                    stats.total_chunks, stats.total_files
                );
            }
            Err(_) => {
                println!("      {}", "Could not load stats".dimmed());
            }
        },
        Err(_) => {
            println!("      {}", "Could not open database".dimmed());
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_mismatch_error_is_actionable() {
        let meta = crate::vectordb::DbMetadata::current("old-model", 384);
        let err = model_mismatch_error(Path::new("/repo/.fila.db"), &meta, "new-model", 768);
        let msg = format!("{err:#}");
        assert!(msg.contains("/repo/.fila.db"), "must name the db path: {msg}");
        assert!(msg.contains("old-model"), "must name the stored model: {msg}");
        assert!(msg.contains("384"), "must name the stored dims: {msg}");
        assert!(msg.contains("new-model"), "must name the wanted model: {msg}");
        assert!(msg.contains("768"), "must name the wanted dims: {msg}");
        assert!(msg.contains("Delete the database directory"), "must give the remediation: {msg}");
        assert!(msg.contains("fila index"), "must give the re-index command: {msg}");
    }

    #[test]
    fn schema_mismatch_error_is_actionable() {
        let err = schema_mismatch_error(Path::new("/repo/.fila.db"), 1);
        let msg = format!("{err:#}");
        assert!(msg.contains("/repo/.fila.db"), "must name the db path: {msg}");
        assert!(msg.contains("v1"), "must name the stored schema version: {msg}");
        assert!(
            msg.contains(&format!("v{SCHEMA_VERSION}")),
            "must name the current schema version: {msg}"
        );
        assert!(msg.contains("Delete the database directory"), "must give the remediation: {msg}");
        assert!(msg.contains("fila index"), "must give the re-index command: {msg}");
    }
}
