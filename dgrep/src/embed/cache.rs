use super::batch::EmbeddedChunk;
use super::progress;
use crate::chunker::Chunk;
use crate::info_print;
use anyhow::Result;
use dashmap::DashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Cache for embeddings keyed by chunk hash
///
/// Uses DashMap for concurrent access without locks.
/// Chunks are identified by their content hash (see `Chunk::compute_hash`).
pub struct EmbeddingCache {
    cache: DashMap<String, Vec<f32>>,
    hits: AtomicUsize,
    misses: AtomicUsize,
}

impl EmbeddingCache {
    /// Create a new empty cache
    pub fn new() -> Self {
        Self {
            cache: DashMap::new(),
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
        }
    }

    /// Get embedding from cache if available
    pub fn get(&self, chunk: &Chunk) -> Option<Vec<f32>> {
        if let Some(embedding) = self.cache.get(&chunk.hash) {
            self.hits.fetch_add(1, Ordering::Relaxed);
            Some(embedding.clone())
        } else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            None
        }
    }

    /// Store embedding in cache
    pub fn put(&self, chunk: &Chunk, embedding: Vec<f32>) {
        self.cache.insert(chunk.hash.clone(), embedding);
    }

    /// Store an embedded chunk
    pub fn put_embedded(&self, embedded: &EmbeddedChunk) {
        self.cache
            .insert(embedded.chunk.hash.clone(), embedded.embedding.clone());
    }

    /// Check if cache contains embedding for chunk
    pub fn contains(&self, chunk: &Chunk) -> bool {
        self.cache.contains_key(&chunk.hash)
    }

    /// Get cache statistics
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            size: self.cache.len(),
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
        }
    }

    /// Clear the cache
    pub fn clear(&self) {
        self.cache.clear();
        self.hits.store(0, Ordering::Relaxed);
        self.misses.store(0, Ordering::Relaxed);
    }

    /// Get cache size
    pub fn len(&self) -> usize {
        self.cache.len()
    }

    /// Check if cache is empty
    pub fn is_empty(&self) -> bool {
        self.cache.is_empty()
    }
}

impl Default for EmbeddingCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Cache statistics
#[derive(Debug, Clone)]
pub struct CacheStats {
    pub size: usize,
    pub hits: usize,
    pub misses: usize,
}

impl CacheStats {
    pub fn hit_rate(&self) -> f32 {
        let total = self.hits + self.misses;
        if total == 0 {
            return 0.0;
        }
        self.hits as f32 / total as f32
    }

    pub fn total_requests(&self) -> usize {
        self.hits + self.misses
    }
}

/// Cached batch embedder that uses an embedding cache
pub struct CachedBatchEmbedder {
    pub batch_embedder: super::batch::BatchEmbedder,
    pub(crate) cache: EmbeddingCache,
}

impl CachedBatchEmbedder {
    /// Create a new cached batch embedder
    pub fn new(batch_embedder: super::batch::BatchEmbedder) -> Self {
        Self {
            batch_embedder,
            cache: EmbeddingCache::new(),
        }
    }

    /// Embed chunks using cache when possible
    pub fn embed_chunks(&mut self, chunks: Vec<Chunk>) -> Result<Vec<EmbeddedChunk>> {
        if chunks.is_empty() {
            return Ok(Vec::new());
        }

        let total = chunks.len();
        let mut embedded_chunks = Vec::with_capacity(total);
        let mut chunks_to_embed = Vec::new();

        // Phase A: cache check gets its own bar; the embedding phase installs a
        // fresh bar sized to the chunks actually embedded.
        progress::start(total as u64);
        progress::set_message("checking cache");
        for (idx, chunk) in chunks.iter().enumerate() {
            if let Some(embedding) = self.cache.get(chunk) {
                embedded_chunks.push(EmbeddedChunk::new(chunk.clone(), embedding));
            } else {
                chunks_to_embed.push(chunk.clone());
            }
            progress::set_position(idx as u64 + 1);
        }
        let cached_count = embedded_chunks.len();
        let to_embed_count = chunks_to_embed.len();
        progress::finish(format!(
            "checked cache: {cached_count} cached, {to_embed_count} to embed"
        ));
        progress::stop();

        if !chunks_to_embed.is_empty() {
            info_print!(
                "   Found {} in cache, embedding {} new chunks",
                cached_count,
                to_embed_count
            );
            progress::start(to_embed_count as u64);
            progress::set_message("embedding");
            let result = self.batch_embedder.embed_chunks(chunks_to_embed);
            progress::stop();
            let newly_embedded = result?;

            // Store in cache
            for embedded in &newly_embedded {
                self.cache.put_embedded(embedded);
            }

            embedded_chunks.extend(newly_embedded);
        }

        let stats = self.cache.stats();
        info_print!(
            "Cache stats: {} entries, {:.1}% hit rate",
            stats.size,
            stats.hit_rate() * 100.0
        );

        Ok(embedded_chunks)
    }

    /// Embed a single chunk with caching
    pub fn embed_chunk(&mut self, chunk: Chunk) -> Result<EmbeddedChunk> {
        if let Some(embedding) = self.cache.get(&chunk) {
            return Ok(EmbeddedChunk::new(chunk, embedding));
        }

        let embedded = self.batch_embedder.embed_chunk(chunk)?;
        self.cache.put_embedded(&embedded);

        Ok(embedded)
    }

    /// Clear the cache
    pub fn clear_cache(&self) {
        self.cache.clear();
    }

    /// Get embedding dimensions
    pub fn dimensions(&self) -> usize {
        self.batch_embedder.dimensions()
    }

    /// The mini-batch size the underlying batch embedder slices at.
    pub fn batch_size(&self) -> usize {
        self.batch_embedder.batch_size()
    }

    /// The shared embedder handle (query embedding bypasses the chunk cache).
    pub fn embedder(&self) -> &Arc<Mutex<super::embedder::FastEmbedder>> {
        &self.batch_embedder.embedder
    }

    /// Get cache reference
    pub fn cache(&self) -> &EmbeddingCache {
        &self.cache
    }
}
