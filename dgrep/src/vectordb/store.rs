//! Vector store: arroy (ANN) vectors plus heed (LMDB) metadata.
//!
//! Two openers, two handles: [`VectorStore`] is read/write and [`ReadStore`]
//! is a read-only view whose LMDB environment takes no write transactions.
//! Write methods exist only on the read/write handle, so misuse is a compile
//! error. A read-only open requires an already-built index; a missing or
//! unindexed database is an error, never an empty result.

use std::num::NonZeroUsize;
use std::path::Path;
use std::time::SystemTime;

use anyhow::{anyhow, Result};
use arroy::distances::Cosine;
use arroy::{Database as ArroyDatabase, Reader, Writer};
use heed::byteorder::BigEndian;
use heed::types::*;
use heed::{Database, Env, EnvOpenOptions};
use rand::rngs::StdRng;
use rand::SeedableRng;

use crate::embed::EmbeddedChunk;
use crate::info_print;
use crate::vectordb::types::{
    self, get_mtime, ChunkMetadata, DbMetadata, FileMeta, FileStat, ReindexDecision, SearchResult,
    StoreStats,
};

/// Raw LMDB + arroy handle shared by the read and read/write views.
struct StoreInner {
    env: Env,
    vectors: ArroyDatabase<Cosine>,
    chunks: Database<U32<BigEndian>, SerdeBincode<ChunkMetadata>>,
    file_metadata: Database<Str, SerdeBincode<FileMeta>>,
    db_metadata: Database<Str, SerdeBincode<DbMetadata>>,
    dimensions: usize,
}

type SubDbs = (
    ArroyDatabase<Cosine>,
    Database<U32<BigEndian>, SerdeBincode<ChunkMetadata>>,
    Database<Str, SerdeBincode<FileMeta>>,
    Database<Str, SerdeBincode<DbMetadata>>,
);

fn open_sub_dbs(env: &Env) -> Result<SubDbs> {
    let rtxn = env.read_txn()?;
    let vectors: ArroyDatabase<Cosine> = env
        .open_database(&rtxn, Some("vectors"))?
        .ok_or_else(|| anyhow!("missing 'vectors' sub-database"))?;
    let chunks: Database<U32<BigEndian>, SerdeBincode<ChunkMetadata>> = env
        .open_database(&rtxn, Some("chunks"))?
        .ok_or_else(|| anyhow!("missing 'chunks' sub-database"))?;
    let file_metadata: Database<Str, SerdeBincode<FileMeta>> = env
        .open_database(&rtxn, Some("file_metadata"))?
        .ok_or_else(|| anyhow!("missing 'file_metadata' sub-database"))?;
    let db_metadata: Database<Str, SerdeBincode<DbMetadata>> = env
        .open_database(&rtxn, Some("db_metadata"))?
        .ok_or_else(|| anyhow!("missing 'db_metadata' sub-database"))?;
    // Mandatory: LMDB only shares these handles with the env once the opening
    // transaction commits. Dropping it uncommitted makes every later read on
    // this env fail with EINVAL, which the next `read_txn` would surface.
    rtxn.commit()?;
    Ok((vectors, chunks, file_metadata, db_metadata))
}

/// Dimensions recorded in the built arroy index, or `None` when there is none.
/// Any other probe failure (I/O, decode) is surfaced, never reported as "not built".
fn probe_indexed(env: &Env, vectors: &ArroyDatabase<Cosine>) -> Result<Option<usize>> {
    let rtxn = env.read_txn()?;
    Ok(match Reader::open(&rtxn, 0, *vectors) {
        Ok(reader) => Some(reader.dimensions()),
        Err(arroy::Error::MissingMetadata(_)) | Err(arroy::Error::NeedBuild(_)) => None,
        Err(e) => return Err(e.into()),
    })
}

/// LMDB refuses a second open of an environment whose options differ from the
/// ones first written into the data file, so both openers must agree on every
/// option.
const MAP_SIZE_BYTES: usize = 10 * 1024 * 1024 * 1024;
const MAX_DBS: u32 = 10;

/// Read-only view of an indexed vector store. No write transactions are
/// possible; obtain one via [`VectorStore::open_readonly`].
pub struct ReadStore {
    inner: StoreInner,
    indexed: bool,
}

impl ReadStore {
    /// Dimensions of the stored embeddings.
    pub fn dimensions(&self) -> usize {
        self.inner.dimensions
    }

    /// Check if the index is built.
    pub fn is_indexed(&self) -> bool {
        self.indexed
    }

    /// Search for similar chunks
    ///
    /// # Arguments
    /// * `query_embedding` - The query vector
    /// * `limit` - Maximum number of results to return
    ///
    /// # Returns
    /// Vector of search results with metadata and scores
    pub fn search(&self, query_embedding: &[f32], limit: usize) -> Result<Vec<SearchResult>> {
        if query_embedding.len() != self.inner.dimensions {
            return Err(anyhow!(
                "Query embedding dimension mismatch: expected {}, got {}",
                self.inner.dimensions,
                query_embedding.len()
            ));
        }

        if !self.indexed {
            return Err(anyhow!(
                "Index not built. Call build_index() after inserting chunks."
            ));
        }

        let rtxn = self.inner.env.read_txn()?;
        let reader = Reader::open(&rtxn, 0, self.inner.vectors)?;

        // Perform ANN search with quality boost
        let mut query = reader.nns(limit);

        // Improve search quality by exploring more candidates
        if let Some(n_trees) = NonZeroUsize::new(reader.n_trees()) {
            if let Some(search_k) = NonZeroUsize::new(limit * n_trees.get() * 15) {
                query.search_k(search_k);
            }
        }

        let results = query.by_vector(&rtxn, query_embedding)?;

        // Fetch metadata for each result
        let mut search_results = Vec::new();

        for (id, distance) in results {
            if let Some(metadata) = self.inner.chunks.get(&rtxn, &id)? {
                search_results.push(SearchResult {
                    id,
                    content: metadata.content,
                    path: metadata.path,
                    start_line: metadata.start_line,
                    end_line: metadata.end_line,
                    kind: metadata.kind,
                    signature: metadata.signature,
                    docstring: metadata.docstring,
                    context: metadata.context,
                    hash: metadata.hash,
                    distance,
                    score: 1.0 - distance, // Convert distance to similarity score
                    context_prev: metadata.context_prev,
                    context_next: metadata.context_next,
                });
            }
        }

        Ok(search_results)
    }

    pub fn stats(&self) -> Result<StoreStats> {
        let rtxn = self.inner.env.read_txn()?;

        let total_chunks = self.inner.chunks.len(&rtxn)?;

        // Count unique files
        let mut unique_files = std::collections::HashSet::new();
        for result in self.inner.chunks.iter(&rtxn)? {
            let (_, metadata) = result?;
            unique_files.insert(metadata.path.clone());
        }

        Ok(StoreStats {
            total_chunks: total_chunks as usize,
            total_files: unique_files.len(),
            indexed: self.indexed,
            dimensions: self.inner.dimensions,
        })
    }

    /// Get a chunk by ID
    pub fn get_chunk(&self, id: u32) -> Result<Option<ChunkMetadata>> {
        let rtxn = self.inner.env.read_txn()?;
        Ok(self.inner.chunks.get(&rtxn, &id)?)
    }

    /// Get a chunk as SearchResult (for hybrid search)
    pub fn get_chunk_as_result(&self, id: u32) -> Result<Option<SearchResult>> {
        let rtxn = self.inner.env.read_txn()?;
        if let Some(meta) = self.inner.chunks.get(&rtxn, &id)? {
            Ok(Some(SearchResult {
                id,
                content: meta.content,
                path: meta.path,
                start_line: meta.start_line,
                end_line: meta.end_line,
                kind: meta.kind,
                signature: meta.signature,
                docstring: meta.docstring,
                context: meta.context,
                hash: meta.hash,
                distance: 0.0,
                score: 0.0, // Will be set by caller
                context_prev: meta.context_prev,
                context_next: meta.context_next,
            }))
        } else {
            Ok(None)
        }
    }

    /// Get the database file size in bytes
    pub fn db_size(&self) -> Result<u64> {
        let info = self.inner.env.info();
        Ok(info.map_size as u64)
    }

    /// Paths of all tracked files, in arbitrary order.
    pub fn tracked_files(&self) -> Result<Vec<String>> {
        let rtxn = self.inner.env.read_txn()?;
        let mut files = Vec::new();
        for item in self.inner.file_metadata.iter(&rtxn)? {
            let (path_str, _meta) = item?;
            files.push(path_str.to_string());
        }
        Ok(files)
    }

    /// Find files that were deleted (exist in metadata but not on disk)
    pub fn find_deleted_files(&self) -> Result<Vec<(String, Vec<u32>)>> {
        let rtxn = self.inner.env.read_txn()?;
        let mut deleted = Vec::new();

        for item in self.inner.file_metadata.iter(&rtxn)? {
            let (path_str, meta) = item?;
            let path = std::path::PathBuf::from(path_str);
            if !path.exists() {
                deleted.push((path_str.to_string(), meta.chunk_ids.clone()));
            }
        }

        Ok(deleted)
    }

    /// The database metadata exactly as stored, or `None` for a new database.
    /// Compare with [`DbMetadata::is_current`] to detect model changes.
    pub fn get_db_metadata(&self) -> Result<Option<DbMetadata>> {
        let rtxn = self.inner.env.read_txn()?;
        Ok(self.inner.db_metadata.get(&rtxn, "metadata")?)
    }

    /// Get file metadata statistics
    pub fn file_metadata_stats(&self) -> Result<(usize, usize, u64)> {
        let rtxn = self.inner.env.read_txn()?;
        let mut total_files = 0;
        let mut total_chunks = 0;
        let mut total_size = 0u64;

        for item in self.inner.file_metadata.iter(&rtxn)? {
            let (_path, meta) = item?;
            total_files += 1;
            total_chunks += meta.chunk_count;
            total_size += meta.size;
        }

        Ok((total_files, total_chunks, total_size))
    }
}

/// Read/write vector store handle.
pub struct VectorStore {
    inner: StoreInner,
    next_id: u32,
    indexed: bool,
}

impl VectorStore {
    /// Create or open a vector store (read/write)
    ///
    /// # Arguments
    /// * `db_path` - Path to the database directory (e.g., ".fila.db")
    /// * `dimensions` - Dimensionality of embeddings (e.g., 384, 768)
    pub fn new(db_path: &Path, dimensions: usize) -> Result<Self> {
        info_print!("⧖ Opening vector database at: {}", db_path.display());

        // Create database directory (LMDB expects a directory, not a file)
        std::fs::create_dir_all(db_path)?;

        // One-time cleanup of the retired JSON metadata store
        let legacy_meta = db_path.join("file_meta.json");
        if legacy_meta.exists() && std::fs::remove_file(&legacy_meta).is_err() {
            eprintln!("Warning: could not remove legacy {}", legacy_meta.display());
        }

        // Open LMDB environment
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(MAP_SIZE_BYTES)
                .max_dbs(MAX_DBS)
                .open(db_path)?
        };

        // Open or create databases
        let mut wtxn = env.write_txn()?;

        let vectors: ArroyDatabase<Cosine> = env.create_database(&mut wtxn, Some("vectors"))?;
        let chunks: Database<U32<BigEndian>, SerdeBincode<ChunkMetadata>> =
            env.create_database(&mut wtxn, Some("chunks"))?;
        let file_metadata: Database<Str, SerdeBincode<FileMeta>> =
            env.create_database(&mut wtxn, Some("file_metadata"))?;
        let db_metadata: Database<Str, SerdeBincode<DbMetadata>> =
            env.create_database(&mut wtxn, Some("db_metadata"))?;

        // Get the next ID by counting existing chunks
        let next_id = chunks.len(&wtxn)? as u32;

        wtxn.commit()?;

        // Check if database is already indexed by trying to open a reader.
        // The transaction must commit: an uncommitted opening leaves the env
        // unable to serve later reads (see `open_sub_dbs`).
        let indexed = if next_id > 0 {
            let rtxn = env.read_txn()?;
            let indexed = Reader::open(&rtxn, 0, vectors).is_ok();
            rtxn.commit()?;
            indexed
        } else {
            false
        };

        info_print!("Database opened (next_id: {})", next_id);

        Ok(Self {
            inner: StoreInner {
                env,
                vectors,
                chunks,
                file_metadata,
                db_metadata,
                dimensions,
            },
            next_id,
            indexed,
        })
    }

    /// Open an existing, indexed store for search only (read-only).
    ///
    /// Mirrors [`crate::fts::FtsStore::open_readonly`]'s contract: a missing or
    /// unindexed database is an error, never an empty result. Takes no LMDB
    /// write transaction, so it does not contend with other writers.
    pub fn open_readonly(db_path: &Path) -> Result<ReadStore> {
        if !db_path.is_dir() {
            return Err(anyhow!(
                "Vector database not found at {} (run `fila index` first)",
                db_path.display()
            ));
        }

        // SAFETY: heed requires unsafe for env open; options must match `new`.
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(MAP_SIZE_BYTES)
                .max_dbs(MAX_DBS)
                .open(db_path)?
        };
        let (vectors, chunks, file_metadata, db_metadata) = open_sub_dbs(&env)?;
        // Dimensions come from the built index, not from `db_metadata`: the
        // index is what search actually reads, and writers like `sync` rebuild
        // it without touching that record.
        let Some(dimensions) = probe_indexed(&env, &vectors)? else {
            return Err(anyhow!(
                "Vector index not built at {} (run `fila index` first)",
                db_path.display()
            ));
        };

        Ok(ReadStore {
            inner: StoreInner {
                env,
                vectors,
                chunks,
                file_metadata,
                db_metadata,
                // Search validates query embeddings against this, so it must be
                // the index's own dimension count.
                dimensions,
            },
            indexed: true,
        })
    }

    /// Dimensions of the stored embeddings.
    pub fn dimensions(&self) -> usize {
        self.inner.dimensions
    }

    /// Check if the index is built
    pub fn is_indexed(&self) -> bool {
        self.indexed
    }

    pub fn search(&self, query_embedding: &[f32], limit: usize) -> Result<Vec<SearchResult>> {
        self.as_read().search(query_embedding, limit)
    }

    pub fn stats(&self) -> Result<StoreStats> {
        self.as_read().stats()
    }

    pub fn get_chunk(&self, id: u32) -> Result<Option<ChunkMetadata>> {
        self.as_read().get_chunk(id)
    }

    pub fn get_chunk_as_result(&self, id: u32) -> Result<Option<SearchResult>> {
        self.as_read().get_chunk_as_result(id)
    }

    pub fn db_size(&self) -> Result<u64> {
        self.as_read().db_size()
    }

    pub fn tracked_files(&self) -> Result<Vec<String>> {
        self.as_read().tracked_files()
    }

    pub fn find_deleted_files(&self) -> Result<Vec<(String, Vec<u32>)>> {
        self.as_read().find_deleted_files()
    }

    pub fn get_db_metadata(&self) -> Result<Option<DbMetadata>> {
        self.as_read().get_db_metadata()
    }

    pub fn file_metadata_stats(&self) -> Result<(usize, usize, u64)> {
        self.as_read().file_metadata_stats()
    }

    /// Borrow the read-only view; the write handle keeps the full read API
    /// without duplicating implementations.
    pub fn as_read(&self) -> ReadStore {
        ReadStore {
            inner: StoreInner {
                env: self.inner.env.clone(),
                vectors: self.inner.vectors,
                chunks: self.inner.chunks,
                file_metadata: self.inner.file_metadata,
                db_metadata: self.inner.db_metadata,
                dimensions: self.inner.dimensions,
            },
            indexed: self.indexed,
        }
    }

    /// Insert embedded chunks into the database
    ///
    /// Returns the number of chunks inserted
    pub fn insert_chunks(&mut self, chunks: Vec<EmbeddedChunk>) -> Result<usize> {
        if chunks.is_empty() {
            return Ok(0);
        }

        info_print!("Inserting {} chunks...", chunks.len());

        let mut wtxn = self.inner.env.write_txn()?;
        let writer = Writer::new(self.inner.vectors, 0, self.inner.dimensions);

        for chunk in &chunks {
            let id = self.next_id;

            // Check embedding dimensions
            if chunk.embedding.len() != self.inner.dimensions {
                return Err(anyhow!(
                    "Embedding dimension mismatch: expected {}, got {}",
                    self.inner.dimensions,
                    chunk.embedding.len()
                ));
            }

            // Add vector to arroy
            writer.add_item(&mut wtxn, id, &chunk.embedding)?;

            // Store metadata
            let metadata = ChunkMetadata::from_embedded_chunk(chunk);
            self.inner.chunks.put(&mut wtxn, &id, &metadata)?;

            self.next_id += 1;
        }

        wtxn.commit()?;

        // Mark as not indexed (need to rebuild index after inserts)
        self.indexed = false;

        info_print!(
            "Inserted {} chunks (IDs: {}-{})",
            chunks.len(),
            self.next_id - chunks.len() as u32,
            self.next_id - 1
        );

        Ok(chunks.len())
    }

    /// Build the vector index
    ///
    /// Must be called after inserting chunks and before searching
    pub fn build_index(&mut self) -> Result<()> {
        info_print!(" Building vector index...");

        let mut wtxn = self.inner.env.write_txn()?;
        let writer = Writer::new(self.inner.vectors, 0, self.inner.dimensions);

        let mut rng = StdRng::seed_from_u64(rand::random());
        writer.builder(&mut rng).build(&mut wtxn)?;

        wtxn.commit()?;

        self.indexed = true;

        info_print!("Index built successfully");
        Ok(())
    }

    /// Delete chunks by their IDs
    ///
    /// Returns the number of chunks deleted
    pub fn delete_chunks(&mut self, chunk_ids: &[u32]) -> Result<usize> {
        if chunk_ids.is_empty() {
            return Ok(0);
        }

        let mut wtxn = self.inner.env.write_txn()?;
        let writer = Writer::new(self.inner.vectors, 0, self.inner.dimensions);

        let mut deleted = 0;
        for &id in chunk_ids {
            // Delete from vector database
            if writer.del_item(&mut wtxn, id).is_ok() {
                deleted += 1;
            }
            // Delete from metadata
            self.inner.chunks.delete(&mut wtxn, &id)?;
        }

        wtxn.commit()?;

        // Mark as needing re-index
        if deleted > 0 {
            self.indexed = false;
        }

        Ok(deleted)
    }

    /// Delete all chunks from a specific file
    ///
    /// Returns the IDs of deleted chunks
    pub fn delete_file_chunks(&mut self, file_path: &str) -> Result<Vec<u32>> {
        // First, find all chunk IDs for this file
        let rtxn = self.inner.env.read_txn()?;
        let mut chunk_ids = Vec::new();

        for result in self.inner.chunks.iter(&rtxn)? {
            let (id, metadata) = result?;
            if metadata.path == file_path {
                chunk_ids.push(id);
            }
        }
        drop(rtxn);

        if chunk_ids.is_empty() {
            return Ok(vec![]);
        }

        // Delete the chunks
        self.delete_chunks(&chunk_ids)?;

        Ok(chunk_ids)
    }

    /// Insert chunks and return their assigned IDs
    ///
    /// Useful for tracking which chunks belong to which file
    pub fn insert_chunks_with_ids(&mut self, chunks: Vec<EmbeddedChunk>) -> Result<Vec<u32>> {
        if chunks.is_empty() {
            return Ok(vec![]);
        }

        let start_id = self.next_id;
        let mut wtxn = self.inner.env.write_txn()?;
        let writer = Writer::new(self.inner.vectors, 0, self.inner.dimensions);

        for chunk in &chunks {
            let id = self.next_id;

            if chunk.embedding.len() != self.inner.dimensions {
                return Err(anyhow!(
                    "Embedding dimension mismatch: expected {}, got {}",
                    self.inner.dimensions,
                    chunk.embedding.len()
                ));
            }

            writer.add_item(&mut wtxn, id, &chunk.embedding)?;
            let metadata = ChunkMetadata::from_embedded_chunk(chunk);
            self.inner.chunks.put(&mut wtxn, &id, &metadata)?;

            self.next_id += 1;
        }

        wtxn.commit()?;
        self.indexed = false;

        let ids: Vec<u32> = (start_id..self.next_id).collect();
        Ok(ids)
    }

    /// Clear all data from the database
    pub fn clear(&mut self) -> Result<()> {
        info_print!("  Clearing database...");

        let mut wtxn = self.inner.env.write_txn()?;

        // Clear all databases
        self.inner.chunks.clear(&mut wtxn)?;
        self.inner.vectors.clear(&mut wtxn)?;
        self.inner.file_metadata.clear(&mut wtxn)?;
        self.inner.db_metadata.clear(&mut wtxn)?;

        wtxn.commit()?;

        self.next_id = 0;
        self.indexed = false;

        info_print!("Database cleared");
        Ok(())
    }

    /// Check whether a file needs re-indexing.
    /// Returns: (needs_reindex, existing_chunk_ids_to_delete)
    ///
    /// When only the mtime changed (e.g. `touch`), the stored mtime/size are
    /// refreshed in a write txn so subsequent checks take the mtime fast path
    /// instead of re-hashing the file.
    pub fn check_file_needs_reindex(&mut self, path: &Path) -> Result<(bool, Vec<u32>)> {
        let path_str = path.to_string_lossy().to_string();
        let stat = std::fs::metadata(path)?;
        let cur = FileStat {
            mtime: stat
                .modified()?
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_secs(),
            size: stat.len(),
        };

        let rtxn = self.inner.env.read_txn()?;
        let stored = self.inner.file_metadata.get(&rtxn, &path_str)?;
        let Some(stored) = stored else {
            drop(rtxn);
            return Ok((true, vec![]));
        };
        // Hash only when the mtime/size fast path cannot settle it.
        let cur_hash = if stored.mtime == cur.mtime && stored.size == cur.size {
            None
        } else {
            Some(types::compute_hash(path)?)
        };

        let decision = match cur_hash {
            None => types::reindex_decision(Some(&stored), cur, ""),
            Some(hash) => types::reindex_decision(Some(&stored), cur, &hash),
        };
        drop(rtxn);

        match decision {
            ReindexDecision::Unchanged => Ok((false, vec![])),
            ReindexDecision::TouchOnly => {
                let mut meta = stored;
                meta.mtime = cur.mtime;
                meta.size = cur.size;
                let mut wtxn = self.inner.env.write_txn()?;
                self.inner.file_metadata.put(&mut wtxn, &path_str, &meta)?;
                wtxn.commit()?;
                Ok((false, vec![]))
            }
            decision => {
                let needs = decision.needs_reindex();
                Ok((needs, decision.old_chunk_ids()))
            }
        }
    }

    /// Update metadata for a file after indexing
    pub fn update_file_metadata(&mut self, path: &Path, chunk_ids: Vec<u32>) -> Result<()> {
        let path_str = path.to_string_lossy().to_string();
        let hash = types::compute_hash(path)?;
        let mtime = get_mtime(path)?;
        let size = std::fs::metadata(path)?.len();

        let meta = FileMeta {
            hash,
            mtime,
            size,
            chunk_count: chunk_ids.len(),
            chunk_ids,
        };

        let mut wtxn = self.inner.env.write_txn()?;
        self.inner.file_metadata.put(&mut wtxn, &path_str, &meta)?;
        wtxn.commit()?;

        Ok(())
    }

    /// Remove metadata for a deleted file
    /// Returns the chunk IDs that were associated with the file
    pub fn remove_file_metadata(&mut self, path: &Path) -> Result<Option<Vec<u32>>> {
        let path_str = path.to_string_lossy().to_string();

        let mut wtxn = self.inner.env.write_txn()?;
        let chunk_ids = self
            .inner
            .file_metadata
            .get(&wtxn, &path_str)?
            .map(|meta| meta.chunk_ids.clone());

        self.inner.file_metadata.delete(&mut wtxn, &path_str)?;
        wtxn.commit()?;

        Ok(chunk_ids)
    }

    /// Save database metadata
    pub fn save_db_metadata(
        &mut self,
        model_name: &str,
        dimensions: usize,
        mark_full_index: bool,
    ) -> Result<()> {
        let mut meta = DbMetadata::current(model_name, dimensions);

        if mark_full_index {
            meta.last_full_index = Some(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)?
                    .as_secs(),
            );
        }

        let mut wtxn = self.inner.env.write_txn()?;
        self.inner.db_metadata.put(&mut wtxn, "metadata", &meta)?;
        wtxn.commit()?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::{Chunk, ChunkKind};
    use crate::embed::EmbeddedChunk;
    use crate::vectordb::SCHEMA_VERSION;
    use std::time::SystemTime;
    use tempfile::tempdir;

    #[test]
    fn test_vector_store_creation() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let store = VectorStore::new(&db_path, 384);
        assert!(store.is_ok());

        let store = store.unwrap();
        assert_eq!(store.dimensions(), 384);
        assert!(!store.is_indexed());
    }

    #[test]
    fn test_insert_and_search() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let mut store = VectorStore::new(&db_path, 4).unwrap();

        // Create test chunks with different embeddings
        let chunks = vec![
            EmbeddedChunk::new(
                Chunk::new(
                    "fn authenticate() {}".to_string(),
                    0,
                    1,
                    ChunkKind::Function,
                    "auth.rs".to_string(),
                ),
                vec![1.0, 0.0, 0.0, 0.0], // Close to query
            ),
            EmbeddedChunk::new(
                Chunk::new(
                    "fn calculate() {}".to_string(),
                    2,
                    3,
                    ChunkKind::Function,
                    "math.rs".to_string(),
                ),
                vec![0.0, 1.0, 0.0, 0.0], // Far from query
            ),
        ];

        // Insert
        let count = store.insert_chunks(chunks).unwrap();
        assert_eq!(count, 2);

        // Build index
        store.build_index().unwrap();
        assert!(store.is_indexed());

        // Search with query similar to first chunk
        let query = vec![0.9, 0.1, 0.0, 0.0];
        let results = store.search(&query, 2).unwrap();

        assert_eq!(results.len(), 2);
        // First result should be the authenticate function (closer to query)
        assert!(results[0].content.contains("authenticate"));
        assert!(results[0].score > results[1].score);
    }

    #[test]
    fn test_stats() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let mut store = VectorStore::new(&db_path, 4).unwrap();

        let chunks = vec![
            EmbeddedChunk::new(
                Chunk::new(
                    "fn test1() {}".to_string(),
                    0,
                    1,
                    ChunkKind::Function,
                    "file1.rs".to_string(),
                ),
                vec![1.0, 0.0, 0.0, 0.0],
            ),
            EmbeddedChunk::new(
                Chunk::new(
                    "fn test2() {}".to_string(),
                    0,
                    1,
                    ChunkKind::Function,
                    "file2.rs".to_string(),
                ),
                vec![0.0, 1.0, 0.0, 0.0],
            ),
        ];

        store.insert_chunks(chunks).unwrap();
        store.build_index().unwrap();

        let stats = store.stats().unwrap();
        assert_eq!(stats.total_chunks, 2);
        assert_eq!(stats.total_files, 2);
        assert!(stats.indexed);
        assert_eq!(stats.dimensions, 4);
    }

    #[test]
    fn test_clear() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let mut store = VectorStore::new(&db_path, 4).unwrap();

        let chunks = vec![EmbeddedChunk::new(
            Chunk::new(
                "fn test() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "test.rs".to_string(),
            ),
            vec![1.0, 0.0, 0.0, 0.0],
        )];

        store.insert_chunks(chunks).unwrap();
        store.build_index().unwrap();

        let stats = store.stats().unwrap();
        assert_eq!(stats.total_chunks, 1);

        store.clear().unwrap();

        let stats = store.stats().unwrap();
        assert_eq!(stats.total_chunks, 0);
        assert!(!stats.indexed);
    }

    #[test]
    fn test_get_chunk() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let mut store = VectorStore::new(&db_path, 4).unwrap();

        let chunks = vec![EmbeddedChunk::new(
            Chunk::new(
                "fn test() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "test.rs".to_string(),
            ),
            vec![1.0, 0.0, 0.0, 0.0],
        )];

        store.insert_chunks(chunks).unwrap();

        let metadata = store.get_chunk(0).unwrap();
        assert!(metadata.is_some());

        let metadata = metadata.unwrap();
        assert_eq!(metadata.content, "fn test() {}");
        assert_eq!(metadata.path, "test.rs");
    }

    #[test]
    fn test_persistence() {
        let temp_dir = tempdir().unwrap();
        let db_path = temp_dir.path().join("test.db");

        // First session: insert and close
        {
            let mut store = VectorStore::new(&db_path, 4).unwrap();

            let chunks = vec![EmbeddedChunk::new(
                Chunk::new(
                    "fn test() {}".to_string(),
                    0,
                    1,
                    ChunkKind::Function,
                    "test.rs".to_string(),
                ),
                vec![1.0, 0.0, 0.0, 0.0],
            )];

            store.insert_chunks(chunks).unwrap();
            store.build_index().unwrap();
        }

        // Second session: reopen and verify
        {
            let store = VectorStore::new(&db_path, 4).unwrap();

            let stats = store.stats().unwrap();
            assert_eq!(stats.total_chunks, 1);

            let metadata = store.get_chunk(0).unwrap();
            assert!(metadata.is_some());
        }
    }

    // ========== reindex_decision (pure, no LMDB) ==========

    fn meta(hash: &str, mtime: u64, size: u64, chunk_ids: Vec<u32>) -> FileMeta {
        FileMeta {
            hash: hash.to_string(),
            mtime,
            size,
            chunk_count: chunk_ids.len(),
            chunk_ids,
        }
    }

    #[test]
    fn reindex_unchanged_when_mtime_and_size_match() {
        let stored = meta("h", 100, 42, vec![1, 2]);
        let cur = FileStat {
            mtime: 100,
            size: 42,
        };
        // Hash is irrelevant on the fast path; empty string proves it is unused.
        assert_eq!(
            types::reindex_decision(Some(&stored), cur, ""),
            ReindexDecision::Unchanged
        );
    }

    #[test]
    fn reindex_touch_only_when_hash_matches() {
        let stored = meta("h", 100, 42, vec![1, 2]);
        let cur = FileStat {
            mtime: 200,
            size: 42,
        };
        let decision = types::reindex_decision(Some(&stored), cur, "h");
        assert!(decision.is_touch_only());
        assert!(!decision.needs_reindex());
        assert!(decision.old_chunk_ids().is_empty());
    }

    #[test]
    fn reindex_changed_returns_old_chunk_ids() {
        let stored = meta("old", 100, 42, vec![7, 8, 9]);
        let cur = FileStat {
            mtime: 200,
            size: 50,
        };
        let decision = types::reindex_decision(Some(&stored), cur, "new");
        assert_eq!(
            decision,
            ReindexDecision::Changed {
                old_chunk_ids: vec![7, 8, 9]
            }
        );
        assert!(decision.needs_reindex());
    }

    #[test]
    fn reindex_new_without_stored_meta() {
        let cur = FileStat {
            mtime: 100,
            size: 42,
        };
        let decision = types::reindex_decision(None, cur, "h");
        assert_eq!(decision, ReindexDecision::New);
        assert!(decision.needs_reindex());
        assert!(decision.old_chunk_ids().is_empty());
    }

    // ========== check_file_needs_reindex (LMDB) ==========

    #[test]
    fn check_touch_updates_stored_mtime() {
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };
        let file = dir.path().join("f.txt");
        std::fs::write(&file, "hello").unwrap();

        let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();

        // New file -> needs re-index, no old chunks
        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(needs);
        assert!(ids.is_empty());

        store.update_file_metadata(&file, vec![1, 2]).unwrap();

        // Unchanged -> fast path
        let (needs, _) = store.check_file_needs_reindex(&file).unwrap();
        assert!(!needs);

        // Touch: mtime changes, content does not
        let future = SystemTime::now() + std::time::Duration::from_secs(10);
        set_mtime(&file, future);

        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(!needs, "touched file must not require re-index");
        assert!(ids.is_empty());

        // The stored mtime was refreshed, so the next check takes the
        // mtime+size fast path instead of re-reading the file.
        assert_stored_mtime_matches_disk(&store, &file);

        let tracked = store.tracked_files().unwrap();
        assert_eq!(tracked.len(), 1);

        let (files, chunks, size) = store.file_metadata_stats().unwrap();
        assert_eq!((files, chunks), (1, 2));
        assert_eq!(size, 5);
    }

    #[test]
    fn check_touch_then_check_again_takes_fast_path() {
        // Stage 5 regression: the pre-fix check saw a touch, confirmed the
        // hash, but never refreshed the stored mtime, so every later check
        // paid a full BLAKE3 read. The stored mtime must match the disk
        // mtime after the touch check — that equality is exactly the fast
        // path's condition, so the follow-up check cannot hash.
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };
        let file = dir.path().join("f.txt");
        std::fs::write(&file, "payload").unwrap();

        let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();
        store.check_file_needs_reindex(&file).unwrap();
        store.update_file_metadata(&file, vec![1]).unwrap();

        set_mtime(
            &file,
            SystemTime::now() + std::time::Duration::from_secs(10),
        );
        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(!needs);
        assert!(ids.is_empty());

        // Fast-path condition holds: stored mtime == on-disk mtime.
        assert_stored_mtime_matches_disk(&store, &file);

        // Second check after the refresh: unchanged, still no old chunks.
        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(!needs);
        assert!(ids.is_empty());
    }

    #[test]
    fn check_changed_content_returns_old_chunk_ids() {
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };
        let file = dir.path().join("f.txt");
        std::fs::write(&file, "v1").unwrap();

        let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();
        store.check_file_needs_reindex(&file).unwrap();
        store.update_file_metadata(&file, vec![4, 5]).unwrap();

        // Same size, different content: bump mtime to force the slow path
        std::fs::write(&file, "v2").unwrap();
        set_mtime(
            &file,
            SystemTime::now() + std::time::Duration::from_secs(10),
        );

        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(needs);
        assert_eq!(ids, vec![4, 5]);
    }

    #[test]
    fn reindex_records_new_chunk_ids_after_update() {
        // Stage 5 regression (stale-ID scenario): after a re-index records
        // new chunk IDs, the next check must return exactly those IDs —
        // never IDs left over from an earlier generation of the file.
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };
        let file = dir.path().join("f.txt");
        std::fs::write(&file, "v1").unwrap();

        let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();
        store.update_file_metadata(&file, vec![1, 2, 3]).unwrap();

        // First re-index: content changed, old generation (1,2,3) is reported.
        std::fs::write(&file, "v2").unwrap();
        set_mtime(
            &file,
            SystemTime::now() + std::time::Duration::from_secs(10),
        );
        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(needs);
        assert_eq!(ids, vec![1, 2, 3]);

        // Re-index completes: new generation (4,5) is recorded.
        store.update_file_metadata(&file, vec![4, 5]).unwrap();

        // Second change: only the new IDs may come back; the old generation
        // must be gone. mtime is stored with whole-second granularity, so
        // the bump must clear the second stored above (which was itself a
        // future timestamp), and the size must change too — equal size plus
        // a colliding mtime second is exactly the fast path's "unchanged"
        // condition.
        std::fs::write(&file, "v3-longer").unwrap();
        set_mtime(
            &file,
            SystemTime::now()
                + std::time::Duration::from_secs(10)
                + std::time::Duration::from_secs(5),
        );
        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(needs);
        assert_eq!(ids, vec![4, 5]);

        // Once indexed, the file is unchanged and yields no IDs.
        store.update_file_metadata(&file, vec![6]).unwrap();
        let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
        assert!(!needs);
        assert!(ids.is_empty());
    }

    #[test]
    fn legacy_db_metadata_version_is_reported_for_reset() {
        // A store written under an old schema keeps its version on disk and
        // `get_db_metadata` reports it verbatim, so the index entry point's
        // `version < SCHEMA_VERSION` check fires. (Per the error+guidance
        // policy that check now errors with remediation guidance instead of
        // wiping; see `index::schema_mismatch_error`.)
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };
        let db_path = dir.path().join("db");

        let mut store = VectorStore::new(&db_path, 4).unwrap();
        store.save_db_metadata("model-a", 4, true).unwrap();

        // Simulate a pre-fila-hash database: rewrite the record with an old
        // schema version.
        let mut wtxn = store.inner.env.write_txn().unwrap();
        let mut legacy = store
            .inner
            .db_metadata
            .get(&wtxn, "metadata")
            .unwrap()
            .expect("metadata just written");
        legacy.version = 1;
        store
            .inner
            .db_metadata
            .put(&mut wtxn, "metadata", &legacy)
            .unwrap();
        wtxn.commit().unwrap();
        drop(store);

        let reopened = VectorStore::new(&db_path, 4).unwrap();
        let stored = reopened.get_db_metadata().unwrap().unwrap();
        assert_eq!(stored.version, 1);
        assert!(
            stored.version < SCHEMA_VERSION,
            "legacy store must trip the reset check"
        );
    }

    #[test]
    fn legacy_file_meta_json_is_removed_on_open() {
        // Stage 4's one-time cleanup: an upgraded database directory still
        // carrying the JSON metadata file must not keep it after the store
        // is opened.
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };
        let db_path = dir.path().join("db");
        std::fs::create_dir_all(&db_path).unwrap();
        let legacy = db_path.join("file_meta.json");
        std::fs::write(&legacy, "{}").unwrap();

        let _store = VectorStore::new(&db_path, 4).unwrap();
        assert!(
            !legacy.exists(),
            "stale file_meta.json must be removed on open"
        );
    }

    #[test]
    fn compute_hash_matches_fila_hash() {
        // Ported from the deleted cache/file_meta.rs: the store's hash must
        // be exactly the `fila:file:v1:` fila-hash fingerprint.
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };
        let file = dir.path().join("f.txt");
        std::fs::write(&file, "hello fila-hash").unwrap();

        assert_eq!(
            types::compute_hash(&file).unwrap(),
            fila_hash::hash_file("fila:file:v1:", &file).unwrap()
        );
    }

    #[test]
    fn db_metadata_reports_stored_model_faithfully() {
        let dir = tempdir();
        let Ok(dir) = dir else {
            eprintln!("skipping: tempdir unavailable");
            return;
        };

        {
            let mut store = VectorStore::new(&dir.path().join("db"), 384).unwrap();
            store.save_db_metadata("model-a", 384, true).unwrap();
        }

        // Reopen: the stored model must be reported verbatim, not synthesized
        // from whatever the caller asks about.
        let store = VectorStore::new(&dir.path().join("db"), 384).unwrap();
        let stored = store.get_db_metadata().unwrap();
        let Some(stored) = stored else {
            panic!("stored DbMetadata must survive a reopen");
        };
        assert_eq!(stored.model_name, "model-a");
        assert_eq!(stored.dimensions, 384);
        assert!(stored.last_full_index.is_some());

        // Mismatch detection must actually fire.
        assert!(stored.is_current("model-a", 384));
        assert!(!stored.is_current("model-b", 384));
        assert!(!stored.is_current("model-a", 768));
    }

    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: i64,
    }

    #[cfg(unix)]
    extern "C" {
        fn utimensat(
            dirfd: i32,
            path: *const std::ffi::c_char,
            times: *const Timespec,
            flags: i32,
        ) -> i32;
    }

    /// Set a file's mtime explicitly (tests need to change mtime without
    /// changing size, and without relying on clock granularity).
    #[cfg(unix)]
    #[expect(
        unsafe_code,
        reason = "libc interop: utimensat with AT_FDCWD and a NUL-terminated path"
    )]
    fn set_mtime(path: &std::path::Path, mtime: SystemTime) {
        const AT_FDCWD: i32 = if cfg!(target_os = "macos") { -2 } else { -100 };
        let secs = mtime.duration_since(SystemTime::UNIX_EPOCH).unwrap();
        let times = [
            Timespec {
                tv_sec: secs.as_secs() as i64,
                tv_nsec: 0,
            },
            Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            },
        ];
        let c_path = std::ffi::CString::new(path.to_string_lossy().as_ref()).unwrap();
        let rc = unsafe { utimensat(AT_FDCWD, c_path.as_ptr(), times.as_ptr(), 0) };
        assert_eq!(rc, 0, "utimensat failed");
    }

    /// Assert the stored mtime equals the file's current mtime, proving a
    /// previous check refreshed it (the fast-path condition).
    fn assert_stored_mtime_matches_disk(store: &VectorStore, file: &std::path::Path) {
        let rtxn = store.inner.env.read_txn().unwrap();
        let key = file.to_string_lossy().to_string();
        let stored = store.inner.file_metadata.get(&rtxn, &key).unwrap();
        let Some(stored) = stored else {
            panic!("no stored metadata for {:?}", file);
        };
        let disk = get_mtime(file).unwrap();
        assert_eq!(
            stored.mtime, disk,
            "stored mtime must be refreshed after a touch-only change"
        );
        assert_eq!(stored.size, std::fs::metadata(file).unwrap().len());
    }

    /// Regression guard: production code in store.rs must use `info_print!`, never raw
    /// `println!` (which leaks into `--format json` stdout).
    #[test]
    fn test_no_raw_println_in_production_code() {
        let src = std::fs::read_to_string("src/vectordb/store.rs");
        let Ok(src) = src else {
            eprintln!("skipping: cannot read src/vectordb/store.rs");
            return;
        };
        let prod = src
            .find("#[cfg(test)]")
            .map(|i| &src[..i])
            .unwrap_or(src.as_str());
        for (n, line) in prod.lines().enumerate() {
            let raw = line.replace("eprintln!", "").replace("info_print!", "");
            assert!(
                !raw.contains("println!"),
                "raw println! at line {}: {} (use info_print!)",
                n + 1,
                line.trim()
            );
        }
    }
}
