// SPDX-License-Identifier: blessing
//! dgrep-backed commands: index/search/stats as data-returning functions.
//!
//! Nothing in this module writes to stdout; presentation is `crate::render`'s job and
//! disk writes are the vector store's own (`.fila.db` next to the indexed repo, or the
//! shared store under the injected [`Paths`]).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use globset::{Glob, GlobSetBuilder};
use serde::Serialize;

use dgrep::chunker::SemanticChunker;
use dgrep::embed::{BatchTuning, EmbeddingService, ModelType};
use dgrep::file::FileWalker;
use dgrep::fts::FtsStore;
use dgrep::index::get_search_db_paths;
use dgrep::paths::Paths;
use dgrep::rerank::{rrf_fusion, vector_only, FusedResult, NeuralReranker};
use dgrep::vectordb::VectorStore;

use crate::candidates::CandidateSet;
use crate::unify;

pub use dgrep::vectordb::SearchResult;

#[cfg(test)]
#[path = "../tests/internal/dgrep_tests.rs"]
mod tests;

// ---------------------------------------------------------------------------
// Index
// ---------------------------------------------------------------------------

/// Inputs for [`index`].
pub struct IndexRequest {
    /// Repository root to index (defaults to `.`).
    pub path: Option<PathBuf>,
    /// Report what would be indexed without touching the database.
    pub dry_run: bool,
    /// Write to the shared global store instead of `<repo>/.fila.db`.
    pub global: bool,
    /// Embedding model override.
    pub model: Option<ModelType>,
    /// Feed grahm symbol context into chunks before embedding (Stage 2.4).
    /// Changes embeddings; toggle consistently or re-index.
    pub enrich: bool,
    /// Files larger than this many bytes are skipped (not read) while chunking.
    pub max_file_size: usize,
    /// Batch-size knobs for the embedding service; defaults when unset.
    pub batch: BatchTuning,
}

/// Products of [`index`], returned before any rendering.
#[derive(Debug, Default, Serialize)]
pub struct IndexProducts {
    pub database_path: PathBuf,
    pub model: String,
    pub dimensions: usize,
    pub dry_run: bool,
    /// True when an existing database was updated; false for a fresh index.
    pub incremental: bool,
    pub files_discovered: usize,
    pub files_indexed: usize,
    pub files_unchanged: usize,
    pub files_deleted: usize,
    pub chunks_created: usize,
    pub chunks_in_store: usize,
    pub fts_documents: usize,
    pub store_bytes: u64,
    /// Chunks enriched with grahm symbol context (only when `enrich` was set).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chunks_enriched: Option<usize>,
}

/// Index a repository into its vector store and return the products.
pub async fn index(req: &IndexRequest, paths: &Paths) -> Result<IndexProducts> {
    let project_path = req.path.clone().unwrap_or_else(|| PathBuf::from("."));
    let canonical = fs::canonicalize(&project_path)
        .with_context(|| format!("path '{}' does not exist", project_path.display()))?;

    let local_db = dgrep::paths::local_db_path(&canonical);
    let global_db = paths.global_db_path(&canonical);
    let global_exists = global_db.exists();

    if local_db.exists() && global_exists {
        return Err(anyhow!(
            "both a local ({}) and a global ({}) database exist; clear one first",
            local_db.display(),
            global_db.display()
        ));
    }
    if req.global && local_db.exists() {
        return Err(anyhow!(
            "local database already exists at {}; cannot create a global one alongside it",
            local_db.display()
        ));
    }
    if !req.global && global_exists {
        return Err(anyhow!(
            "global database already exists at {}; use `index --global` or clear it first",
            global_db.display()
        ));
    }

    let model = req.model.unwrap_or_default();
    let db_path = if req.global {
        create_global_store(paths, &canonical)?
    } else {
        local_db.clone()
    };

    let mut products = IndexProducts {
        database_path: db_path.clone(),
        model: model.name().to_string(),
        dimensions: model.dimensions(),
        dry_run: req.dry_run,
        ..Default::default()
    };

    // Phase 1: discovery
    let (files, stats) = FileWalker::new(project_path).walk()?;
    products.files_discovered = files.len();
    tracing::debug!(
        total_files = stats.total_files,
        skipped_binary = stats.skipped_binary,
        "file discovery complete"
    );
    if files.is_empty() {
        return Ok(products);
    }
    if req.dry_run {
        return Ok(products);
    }

    // Enrichment needs the symbol graph, built before any store is touched so a
    // grahm failure cannot leave a half-written database behind.
    let enrichment = if req.enrich {
        Some(unify::JoinedIndex::load(&canonical).await?)
    } else {
        None
    };

    // Open (or create) the store; a fresh dir means a full index.
    let is_incremental = db_path.exists();
    products.incremental = is_incremental;
    let mut store = VectorStore::new(&db_path, model.dimensions())?;
    if is_incremental {
        if let Some(meta) = store.get_db_metadata()? {
            if !meta.is_current(model.name(), model.dimensions()) {
                return Err(anyhow!(
                    "database was built with model '{}' ({} dims); re-indexing with '{}' requires clearing it first",
                    meta.model_name, meta.dimensions, model.name()
                ));
            }
        }
    }

    // Determine the delta.
    let mut files_to_index: Vec<(dgrep::file::FileInfo, Vec<u32>)> = Vec::new();
    let mut files_to_delete: Vec<(PathBuf, Vec<u32>)> = Vec::new();
    if is_incremental {
        for file in &files {
            match store.check_file_needs_reindex(&file.path) {
                Ok((true, old_ids)) => files_to_index.push((file.clone(), old_ids)),
                Ok((false, _)) => products.files_unchanged += 1,
                Err(_) => files_to_index.push((file.clone(), vec![])),
            }
        }
        for (path, chunk_ids) in store.find_deleted_files()? {
            files_to_delete.push((PathBuf::from(path), chunk_ids));
        }
        if files_to_index.is_empty() && files_to_delete.is_empty() {
            tracing::debug!("database up to date");
            return Ok(products);
        }
    } else {
        files_to_index = files.iter().map(|f| (f.clone(), vec![])).collect();
    }

    // Phase 2: chunking
    let mut chunker = SemanticChunker::new(100, 2000, 10).with_max_file_size(req.max_file_size);
    let mut all_chunks = Vec::new();
    if !dgrep::output::is_verbose() {
        dgrep::embed::progress::start(files_to_index.len() as u64);
    }
    for (file_idx, (file, _)) in files_to_index.iter().enumerate() {
        if dgrep::output::is_verbose() {
            println!("   Chunking {}", file.path.display());
        } else {
            let name = file.path.file_name().unwrap().to_string_lossy();
            dgrep::embed::progress::set_message(name.into_owned());
        }
        if file.size as usize > req.max_file_size {
            tracing::warn!(
                "skipping {} ({} bytes exceeds {} byte limit)",
                file.path.display(),
                file.size,
                req.max_file_size
            );
            dgrep::embed::progress::set_position(file_idx as u64 + 1);
            continue;
        }
        let Ok(source) = fs::read_to_string(&file.path) else {
            dgrep::embed::progress::set_position(file_idx as u64 + 1);
            continue; // non-UTF-8 files are skipped, mirroring dgrep
        };
        let chunks = chunker.chunk_semantic(file.language, &file.path, &source)?;
        all_chunks.extend(chunks);
        dgrep::embed::progress::set_position(file_idx as u64 + 1);
    }
    if !dgrep::output::is_verbose() {
        dgrep::embed::progress::finish("chunked");
        dgrep::embed::progress::stop();
    }
    products.chunks_created = all_chunks.len();

    // Phase 2b: enrichment (optional) — grahm symbol context into chunk breadcrumbs.
    if let Some(joined) = &enrichment {
        let stats = unify::enrich_chunks(&mut all_chunks, joined);
        tracing::info!(
            enriched = stats.enriched,
            nested = stats.nested,
            "enriched chunks with grahm symbol context"
        );
        products.chunks_enriched = Some(stats.enriched);
    }

    // Phase 3: embeddings (preflight: no implicit model download)
    crate::model::ensure_cached(model.into(), paths)?;
    let mut embedding_service = EmbeddingService::with_model_and_paths(model, paths, &req.batch)?;
    let embedded_chunks = if all_chunks.is_empty() {
        vec![]
    } else {
        embedding_service.embed_chunks(all_chunks)?
    };

    // Phase 4: vector + FTS storage
    let stale: Vec<u32> = files_to_index
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .chain(
            files_to_delete
                .iter()
                .flat_map(|(_, ids)| ids.iter().copied()),
        )
        .collect();
    if !stale.is_empty() {
        store.delete_chunks(&stale)?;
    }
    let chunk_ids = store.insert_chunks_with_ids(embedded_chunks.clone())?;
    store.build_index()?;

    let mut fts = FtsStore::new(&db_path)?;
    let had_stale = !stale.is_empty();
    for chunk_id in stale {
        let _ = fts.delete_chunk(chunk_id);
    }
    if had_stale {
        fts.commit()?;
    }
    for (chunk, chunk_id) in embedded_chunks.iter().zip(chunk_ids.iter()) {
        fts.add_chunk(
            *chunk_id,
            &chunk.chunk.content,
            &chunk.chunk.path,
            chunk.chunk.signature.as_deref(),
            &format!("{:?}", chunk.chunk.kind),
            &chunk.chunk.string_literals,
        )?;
    }
    fts.commit()?;
    products.fts_documents = fts.stats()?.num_documents;

    // Per-file metadata
    let mut file_chunks: HashMap<PathBuf, Vec<u32>> = HashMap::new();
    for (chunk, chunk_id) in embedded_chunks.iter().zip(chunk_ids.iter()) {
        file_chunks
            .entry(PathBuf::from(&chunk.chunk.path))
            .or_default()
            .push(*chunk_id);
    }
    for (file, _) in &files_to_index {
        store.update_file_metadata(
            &file.path,
            file_chunks.get(&file.path).cloned().unwrap_or_default(),
        )?;
    }
    for (path, _) in &files_to_delete {
        store.remove_file_metadata(path)?;
    }
    store.save_db_metadata(
        embedding_service.model_name(),
        embedding_service.dimensions(),
        !is_incremental,
    )?;

    // metadata.json for external tooling; carry the prefix version forward on
    // incremental runs (missing = 0, i.e. built before prefixes existed).
    let prefix_version = if is_incremental {
        fs::read_to_string(db_path.join("metadata.json"))
            .ok()
            .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
            .and_then(|j| j.get("prefix_version").and_then(|v| v.as_u64()))
            .unwrap_or(0)
    } else {
        dgrep::embed::PREFIX_VERSION
    };
    // Enrichment changes embeddings; record the state so a later index or
    // search can detect drift (missing on pre-Stage-4 indexes = unenriched).
    let enrich = if is_incremental {
        fs::read_to_string(db_path.join("metadata.json"))
            .ok()
            .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
            .and_then(|j| j.get("enrich").and_then(|v| v.as_bool()))
            .unwrap_or(false)
    } else {
        req.enrich
    };
    let metadata = serde_json::json!({
        "prefix_version": prefix_version,
        "model_short_name": embedding_service.model_short_name(),
        "model_name": embedding_service.model_name(),
        "dimensions": embedding_service.dimensions(),
        "enrich": enrich,
        "indexed_at": chrono::Utc::now().to_rfc3339(),
    });
    fs::write(
        db_path.join("metadata.json"),
        serde_json::to_string_pretty(&metadata)?,
    )?;

    let store_stats = store.stats()?;
    products.files_indexed = files_to_index.len();
    products.files_deleted = files_to_delete.len();
    products.chunks_in_store = store_stats.total_chunks;
    products.store_bytes = dir_size(&db_path)?;

    Ok(products)
}

/// Create the global store directory and record the project mapping, mirroring dgrep's
/// `get_index_db_path` side effects (the mapping keeps `dgrep list` working).
/// Locations come from the injected [`Paths`] so fila-cli and dgrep never diverge.
fn create_global_store(paths: &Paths, canonical_repo: &Path) -> Result<PathBuf> {
    let db_path = paths.global_db_path(canonical_repo);
    fs::create_dir_all(paths.global_stores_root())?;
    fs::create_dir_all(&db_path)?;

    let mapping_file = paths.mapping_file();
    if let Some(parent) = mapping_file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut mappings: HashMap<String, String> = fs::read_to_string(&mapping_file)
        .ok()
        .and_then(|c| serde_json::from_str(&c).ok())
        .unwrap_or_default();
    mappings.insert(
        canonical_repo.to_string_lossy().to_string(),
        db_path.to_string_lossy().to_string(),
    );
    fs::write(&mapping_file, serde_json::to_string_pretty(&mappings)?)?;

    Ok(db_path)
}

fn dir_size(path: &Path) -> Result<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(path)? {
        total += entry?.metadata()?.len();
    }
    Ok(total)
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

/// Inputs for [`search`]; mirrors dgrep's search flags.
pub struct SearchRequest {
    pub query: String,
    pub max_results: usize,
    pub per_file: usize,
    pub sync: bool,
    pub path: Option<PathBuf>,
    pub filter_path: Option<String>,
    /// Glob patterns; a result is kept only when its path matches at least one (OR).
    pub filter_glob: Vec<String>,
    pub model: Option<ModelType>,
    pub vector_only: bool,
    /// Exact-symbol-name lookup plus graph traversal instead of retrieval
    /// (`--graph-only`); set by the CLI, unread by [`search`].
    pub graph_only: bool,
    pub rrf_k: f32,
    pub rerank: bool,
    pub rerank_top: usize,
    /// Post-retrieval, pre-rerank allowlist (`--narrow`).
    pub candidates: Option<CandidateSet>,
    /// Files larger than this many bytes are skipped during an incremental
    /// sync (`sync: true`).
    pub max_file_size: usize,
}

impl SearchRequest {
    /// A request with the CLI defaults.
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            max_results: 25,
            per_file: 1,
            sync: false,
            path: None,
            filter_path: None,
            filter_glob: Vec::new(),
            model: None,
            vector_only: false,
            graph_only: false,
            rrf_k: 20.0,
            rerank: false,
            rerank_top: 50,
            candidates: None,
            max_file_size: dgrep::chunker::DEFAULT_MAX_FILE_SIZE,
        }
    }
}

/// Timing breakdown for a search; `Option` fields are only populated when requested.
#[derive(Debug, Default, Serialize)]
pub struct SearchTimings {
    pub total_ms: u64,
    pub embed_ms: u64,
    pub search_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rerank_ms: Option<u64>,
}

/// Products of [`search`], returned before any rendering.
#[derive(Debug)]
pub struct SearchProducts {
    pub query: String,
    pub results: Vec<SearchResult>,
    pub timings: Option<SearchTimings>,
    /// Whether a candidate allowlist actually narrowed the results.
    ///
    /// `None` when no allowlist was requested; `false` means the allowlist shared no
    /// files with the index and the search ran unfiltered instead.
    pub candidates_applied: Option<bool>,
}

fn no_database(path: &Path) -> anyhow::Error {
    anyhow!(
        "no dgrep database found for '{}'; run `fila index init` first",
        path.display()
    )
}

/// Run a semantic search and return the ranked results.
pub async fn search(
    req: &SearchRequest,
    paths: &Paths,
    with_timings: bool,
) -> Result<SearchProducts> {
    let glob_set = build_glob_set(&req.filter_glob)?;
    let search_root = req.path.clone().unwrap_or_else(|| PathBuf::from("."));
    let db_paths = get_search_db_paths(paths, Some(search_root.clone()))
        .with_context(|| format!("could not resolve path '{}'", search_root.display()))?;
    if db_paths.is_empty() {
        return Err(no_database(&search_root));
    }

    // Stage 4.4 guard: a requested model that disagrees with the index's recorded
    // model queries a different embedding space. Warn on stderr (tracing is not
    // initialized for json/quiet, which suppresses it there by contract); the
    // recorded model still wins when nothing was explicitly requested.
    if let (Some(model), Some(recorded)) = (
        req.model,
        crate::resolution::recorded_index_model(&db_paths[0]),
    ) {
        if recorded != model.short_name() {
            tracing::warn!(
                "index was built with model '{recorded}' but '{requested}' was requested; \
                 results may be unreliable — re-index or align fila.toml/--model",
                requested = model.short_name()
            );
        }
    }
    let (model_type, _dimensions) = resolve_index_model(&db_paths[0], req.model)?;
    crate::model::ensure_cached(model_type.into(), paths)?;

    // Preflight: an allowlist sharing no files with the index cannot narrow anything,
    // so decide that before spending a query embedding and a rerank pass.
    let (candidates, candidates_applied) = match req.candidates.as_ref() {
        None => (None, None),
        Some(set) => {
            let indexed = indexed_paths(&db_paths[0])?;
            if indexed
                .as_ref()
                .is_some_and(|p| set.overlaps_rooted(p, &search_root))
            {
                (Some(set.clone()), Some(true))
            } else {
                tracing::warn!(
                    "candidate allowlist shares no files with the index at '{}'; \
                     searching unfiltered",
                    search_root.display()
                );
                (None, Some(false))
            }
        }
    };

    let total_start = Instant::now();
    // One service, one ONNX session for the whole command: the query embed and any
    // per-database sync below share it. Default tuning suffices for search (the env
    // override still applies inside the embedder); `--update` inherits the same plan.
    let mut embedding_service =
        EmbeddingService::with_model_and_paths(model_type, paths, &BatchTuning::default())?;
    let embed_start = Instant::now();
    let query_embedding = embedding_service.embed_query(&req.query)?;
    let embed_duration = embed_start.elapsed();

    let mut all_results: Vec<SearchResult> = Vec::new();
    let mut search_duration = Duration::ZERO;

    for db_path in &db_paths {
        let db_start = Instant::now();
        if req.sync {
            dgrep::sync::sync(db_path, &mut embedding_service, req.max_file_size)?;
        }

        // Read-only open: search must not take the LMDB write lock.
        let store = VectorStore::open_readonly(db_path)?;
        let retrieval_limit = if req.vector_only {
            req.max_results
        } else {
            200
        };
        let vector_results = store.search(&query_embedding, retrieval_limit)?;

        let fused: Vec<FusedResult> = if req.vector_only {
            vector_only(&vector_results)
        } else {
            match FtsStore::open_readonly(db_path) {
                Ok(fts) => {
                    let fts_results = fts.search(&req.query, retrieval_limit)?;
                    rrf_fusion(&vector_results, &fts_results, req.rrf_k)
                }
                Err(_) => {
                    tracing::warn!(
                        "no FTS index at {}; falling back to vector-only",
                        db_path.display()
                    );
                    vector_only(&vector_results)
                }
            }
        };

        let chunk_id_to_result: HashMap<u32, &SearchResult> =
            vector_results.iter().map(|r| (r.id, r)).collect();

        // Narrow before the rerank budget is spent: only graph-relevant chunks are
        // candidates for `rerank_top` slots.
        let fused: Vec<FusedResult> = match &candidates {
            None => fused,
            Some(set) => fused
                .into_iter()
                .filter(|f| {
                    chunk_id_to_result
                        .get(&f.chunk_id)
                        .is_some_and(|r| set.contains(&r.path))
                })
                .collect(),
        };

        let take = if req.rerank {
            req.rerank_top.min(fused.len())
        } else {
            req.max_results
        };
        for f in fused.iter().take(take) {
            let mut result = match chunk_id_to_result.get(&f.chunk_id) {
                Some(r) => (*r).clone(),
                None => match store.get_chunk_as_result(f.chunk_id)? {
                    Some(r) => r,
                    None => continue,
                },
            };
            result.score = f.rrf_score;
            all_results.push(result);
        }

        search_duration += db_start.elapsed();
    }

    let results = dedupe_and_sort(all_results);
    let (results, rerank_duration) = if req.rerank {
        let start = Instant::now();
        let out = neural_rerank(&req.query, results, paths)?;
        (out, start.elapsed())
    } else {
        (results, Duration::ZERO)
    };

    let results = apply_path_filter(results, req.filter_path.as_deref());
    let results = apply_glob_filter(results, &glob_set);
    let results: Vec<SearchResult> = results.into_iter().take(req.max_results).collect();

    let timings = with_timings.then(|| SearchTimings {
        total_ms: total_start.elapsed().as_millis() as u64,
        embed_ms: embed_duration.as_millis() as u64,
        search_ms: search_duration.as_millis() as u64,
        rerank_ms: req.rerank.then_some(rerank_duration.as_millis() as u64),
    });

    Ok(SearchProducts {
        query: req.query.clone(),
        results,
        timings,
        candidates_applied,
    })
}

/// Files the index tracks, or `None` when the store cannot be listed.
fn indexed_paths(db_path: &Path) -> Result<Option<Vec<String>>> {
    match VectorStore::open_readonly(db_path) {
        Ok(store) => Ok(Some(store.tracked_files()?)),
        Err(e) => {
            tracing::debug!("cannot list index files at {}: {e}", db_path.display(),);
            Ok(None)
        }
    }
}

/// Model + dimensions for an existing index: override wins, then metadata, then default.
fn resolve_index_model(
    db_path: &Path,
    override_model: Option<ModelType>,
) -> Result<(ModelType, usize)> {
    if let Some(model) = override_model {
        return Ok((model, model.dimensions()));
    }
    let metadata_path = db_path.join("metadata.json");
    if let Ok(content) = fs::read_to_string(&metadata_path) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
            if let (Some(name), Some(dims)) = (
                json.get("model_short_name").and_then(|v| v.as_str()),
                json.get("dimensions").and_then(|v| v.as_u64()),
            ) {
                if let Some(model) = ModelType::parse(name) {
                    return Ok((model, dims as usize));
                }
                tracing::warn!("unknown model '{}' in index metadata; using default", name);
            }
        }
    }
    Ok((ModelType::default(), 384))
}

/// Keep the highest-scoring result per (path, start_line, end_line); sort by score.
fn dedupe_and_sort(results: Vec<SearchResult>) -> Vec<SearchResult> {
    let mut seen: HashMap<(String, usize, usize), usize> = HashMap::new();
    let mut deduped: Vec<SearchResult> = Vec::new();
    for result in results {
        let key = (result.path.clone(), result.start_line, result.end_line);
        match seen.get(&key).copied() {
            Some(idx) if result.score > deduped[idx].score => deduped[idx] = result,
            Some(_) => {}
            None => {
                seen.insert(key, deduped.len());
                deduped.push(result);
            }
        }
    }
    deduped.sort_by(|a, b| b.score.total_cmp(&a.score));
    deduped
}

/// Neural reranking; failures degrade to the pre-rerank order rather than erroring.
fn neural_rerank(
    query: &str,
    results: Vec<SearchResult>,
    paths: &Paths,
) -> Result<Vec<SearchResult>> {
    if results.is_empty() {
        return Ok(results);
    }
    let Ok(mut reranker) = NeuralReranker::with_paths(paths) else {
        tracing::warn!("could not load reranker; keeping original order");
        return Ok(results);
    };
    let documents: Vec<String> = results.iter().map(|r| r.content.clone()).collect();
    let scores: Vec<f32> = results.iter().map(|r| r.score).collect();
    match reranker.rerank_and_blend(query, &documents, &scores) {
        Ok(reranked) => {
            let mut out = Vec::with_capacity(results.len());
            for (idx, score) in reranked {
                let mut r = results[idx].clone();
                r.score = score;
                out.push(r);
            }
            Ok(out)
        }
        Err(e) => {
            tracing::warn!("reranking failed: {e}; keeping original order");
            Ok(results)
        }
    }
}

fn apply_path_filter(results: Vec<SearchResult>, filter: Option<&str>) -> Vec<SearchResult> {
    let Some(filter) = filter else { return results };
    let filter = filter.trim_start_matches("./");
    results
        .into_iter()
        .filter(|r| r.path.trim_start_matches("./").starts_with(filter))
        .collect()
}

/// Compile `--filter-glob` patterns; an empty set matches everything.
pub fn build_glob_set(patterns: &[String]) -> Result<Option<globset::GlobSet>> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        builder.add(
            Glob::new(pattern).map_err(|e| anyhow!("invalid --filter-glob '{pattern}': {e}"))?,
        );
    }
    builder
        .build()
        .map(Some)
        .map_err(|e| anyhow!("invalid --filter-glob: {e}"))
}

pub fn apply_glob_filter(
    results: Vec<SearchResult>,
    glob_set: &Option<globset::GlobSet>,
) -> Vec<SearchResult> {
    let Some(set) = glob_set else { return results };
    results
        .into_iter()
        .filter(|r| set.is_match(r.path.trim_start_matches("./")))
        .collect()
}

// ---------------------------------------------------------------------------
// Stats
// ---------------------------------------------------------------------------

/// Products of [`stats`].
#[derive(Debug, Serialize)]
pub struct StatsProducts {
    pub database_path: PathBuf,
    pub model: String,
    pub chunks: usize,
    pub files: usize,
    pub indexed: bool,
    pub dimensions: usize,
    pub bytes: u64,
}

/// Report store statistics for the database backing `path`. Distinguishes "no
/// index here" from "index exists but could not be opened" so callers never
/// tell a user to re-index when the real problem is access or corruption.
pub async fn stats(path: Option<PathBuf>, paths: &Paths) -> Result<StatsProducts> {
    let search_root = path.unwrap_or_else(|| PathBuf::from("."));
    let db_paths = get_search_db_paths(paths, Some(search_root.clone()))?;
    let db_path = db_paths
        .first()
        .ok_or_else(|| no_database(&search_root))?
        .clone();

    let (model, dimensions) = resolve_index_model(&db_path, None)?;
    let store = VectorStore::new(&db_path, dimensions).map_err(|err| {
        anyhow!(
            "index at '{}' exists but could not be opened: {err:#}",
            db_path.display()
        )
    })?;
    let s = store.stats()?;
    let bytes = dir_size(&db_path)?;

    Ok(StatsProducts {
        database_path: db_path,
        model: model.short_name().to_string(),
        chunks: s.total_chunks,
        files: s.total_files,
        indexed: s.indexed,
        dimensions: s.dimensions,
        bytes,
    })
}
