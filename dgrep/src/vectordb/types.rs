//! Shared value types for the vector store: metadata records, search
//! results, and the pure re-index decision logic. No LMDB or arroy handles.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::SystemTime;

use crate::embed::EmbeddedChunk;
use arroy::ItemId;

/// Outcome of comparing a file's on-disk state against its stored metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReindexDecision {
    /// mtime and size match the stored record; content is assumed unchanged.
    Unchanged,
    /// mtime/size differ but the content hash matches (e.g. `touch`); the
    /// stored mtime/size must be refreshed so later checks take the fast path.
    TouchOnly,
    /// Content changed; the carried chunk IDs belong to the old content.
    Changed { old_chunk_ids: Vec<u32> },
    /// No stored metadata; a new file.
    New,
}

impl ReindexDecision {
    pub fn needs_reindex(&self) -> bool {
        !matches!(self, Self::Unchanged | Self::TouchOnly)
    }

    pub fn is_touch_only(&self) -> bool {
        matches!(self, Self::TouchOnly)
    }

    pub fn old_chunk_ids(&self) -> Vec<u32> {
        match self {
            Self::Changed { old_chunk_ids } => old_chunk_ids.clone(),
            _ => vec![],
        }
    }
}

/// Current on-disk state of a file, sampled once per check.
#[derive(Debug, Clone, Copy)]
pub struct FileStat {
    pub mtime: u64,
    pub size: u64,
}

/// Pure re-index decision; hashing the file is the caller's job and only
/// happens when this comparison cannot settle the question.
pub fn reindex_decision(
    stored: Option<&FileMeta>,
    cur: FileStat,
    cur_hash: &str,
) -> ReindexDecision {
    match stored {
        None => ReindexDecision::New,
        Some(meta) if meta.mtime == cur.mtime && meta.size == cur.size => {
            ReindexDecision::Unchanged
        }
        Some(meta) if meta.hash == cur_hash => ReindexDecision::TouchOnly,
        Some(meta) => ReindexDecision::Changed {
            old_chunk_ids: meta.chunk_ids.clone(),
        },
    }
}

/// Streaming content fingerprint (`fila:file:v1:` domain, BLAKE3 via
/// `fila-hash`). Never loads the whole file into memory.
pub fn compute_hash(path: &std::path::Path) -> Result<String> {
    Ok(fila_hash::hash_file("fila:file:v1:", path)?)
}

/// File modification time as unix seconds.
pub fn get_mtime(path: &std::path::Path) -> Result<u64> {
    let mtime = std::fs::metadata(path)?.modified()?;
    Ok(mtime.duration_since(SystemTime::UNIX_EPOCH)?.as_secs())
}

/// Schema version of the on-disk store. Bumped to 2 when content hashing
/// moved from raw SHA-256 to `fila-hash` domain-separated BLAKE3; stores
/// with a lower version carry incompatible digests and must be re-indexed.
/// Defined in `fila_hash::schema` (single source of truth).
pub use fila_hash::schema::VECTOR_STORE_SCHEMA_VERSION as SCHEMA_VERSION;

/// Chunk metadata stored in the database
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkMetadata {
    pub content: String,
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub kind: String,
    pub signature: Option<String>,
    pub docstring: Option<String>,
    pub context: Option<String>,
    pub hash: String,
    /// Lines of code immediately before this chunk (for context)
    #[serde(default)]
    pub context_prev: Option<String>,
    /// Lines of code immediately after this chunk (for context)
    #[serde(default)]
    pub context_next: Option<String>,
}

/// File metadata for incremental indexing
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileMeta {
    /// Content fingerprint (`fila:file:v1:` BLAKE3 digest, see `fila-hash`)
    pub hash: String,
    /// File modification time (for quick change detection)
    pub mtime: u64,
    /// File size in bytes
    pub size: u64,
    /// Number of chunks extracted from this file
    pub chunk_count: usize,
    /// Chunk IDs in the vector store (for deletion on update)
    pub chunk_ids: Vec<u32>,
}

/// Database metadata for model tracking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbMetadata {
    /// Model name used for embeddings
    pub model_name: String,
    /// Embedding dimensions
    pub dimensions: usize,
    /// Last full index timestamp
    pub last_full_index: Option<u64>,
    /// Version for format compatibility
    pub version: u32,
}

impl DbMetadata {
    pub fn current(model_name: &str, dimensions: usize) -> Self {
        Self {
            model_name: model_name.to_string(),
            dimensions,
            last_full_index: None,
            version: SCHEMA_VERSION,
        }
    }

    /// True when the stored model/dims match what the caller is about to use.
    pub fn is_current(&self, model_name: &str, dimensions: usize) -> bool {
        self.model_name == model_name && self.dimensions == dimensions
    }
}

impl ChunkMetadata {
    pub fn from_embedded_chunk(chunk: &EmbeddedChunk) -> Self {
        Self {
            content: chunk.chunk.content.clone(),
            path: chunk.chunk.path.clone(),
            start_line: chunk.chunk.start_line,
            end_line: chunk.chunk.end_line,
            kind: format!("{:?}", chunk.chunk.kind),
            signature: chunk.chunk.signature.clone(),
            docstring: chunk.chunk.docstring.clone(),
            context: if chunk.chunk.context.is_empty() {
                None
            } else {
                Some(chunk.chunk.context.join(" > "))
            },
            hash: chunk.chunk.hash.clone(),
            context_prev: chunk.chunk.context_prev.clone(),
            context_next: chunk.chunk.context_next.clone(),
        }
    }
}
/// Search result with metadata
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub id: ItemId,
    pub content: String,
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub kind: String,
    pub signature: Option<String>,
    pub docstring: Option<String>,
    pub context: Option<String>,
    pub hash: String,
    pub distance: f32,
    pub score: f32, // 1.0 - distance (higher is better)
    /// Lines of code immediately before this chunk (for context)
    pub context_prev: Option<String>,
    /// Lines of code immediately after this chunk (for context)
    pub context_next: Option<String>,
}

/// Statistics about the vector store
#[derive(Debug, Clone)]
pub struct StoreStats {
    pub total_chunks: usize,
    pub total_files: usize,
    pub indexed: bool,
    pub dimensions: usize,
}
