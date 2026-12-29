//! The one embedding seam: build a service, then hand it to every consumer that
//! needs embeddings.
//!
//! A process loads at most one ONNX session, so nothing below this module may
//! construct its own [`FastEmbedder`]. Index, sync, search, and the watch daemon
//! each take an `&EmbeddingService`; `EmbeddingService::new`-style constructors
//! are the only places a session is created.

use anyhow::Result;
use std::sync::{Arc, Mutex};

use super::batch::{truncate_to_bytes, BatchEmbedder, DEFAULT_MAX_INPUT_BYTES};
use super::cache::{CacheStats, CachedBatchEmbedder};
use super::embedder::{FastEmbedder, ModelType};
use crate::chunker::Chunk;
use crate::paths::Paths;

/// High-level embedding service that combines all features.
pub struct EmbeddingService {
    cached_embedder: CachedBatchEmbedder,
    model_type: ModelType,
}

impl EmbeddingService {
    /// Create a new embedding service with default model.
    pub fn new() -> Result<Self> {
        Self::with_model(ModelType::default())
    }

    /// Create a new embedding service with specified model.
    pub fn with_model(model_type: ModelType) -> Result<Self> {
        Self::with_model_and_paths(
            model_type,
            &Paths::from_env(),
            &super::BatchTuning::default(),
        )
    }

    /// Create a new embedding service with specified model, resolving the model
    /// cache from the given [`Paths`]. The resolved batch plan sizes both the
    /// batch layer's mini-batches and the embedder's ORT calls.
    pub fn with_model_and_paths(
        model_type: ModelType,
        paths: &Paths,
        tuning: &super::BatchTuning,
    ) -> Result<Self> {
        let embedder = FastEmbedder::with_model_and_paths(model_type, paths, tuning)?;
        // One batch size for the whole call chain: the batch layer slices chunks
        // at this size and the embedder passes the same number to ORT.
        let batch_size = embedder.batch_plan().size;
        let arc_embedder = Arc::new(Mutex::new(embedder));
        let batch_embedder = BatchEmbedder::new(arc_embedder, batch_size);
        let cached_embedder = CachedBatchEmbedder::new(batch_embedder);

        Ok(Self {
            cached_embedder,
            model_type,
        })
    }

    /// Embed a batch of chunks with caching.
    pub fn embed_chunks(&mut self, chunks: Vec<Chunk>) -> Result<Vec<super::EmbeddedChunk>> {
        self.cached_embedder.embed_chunks(chunks)
    }

    /// Embed a single chunk with caching.
    pub fn embed_chunk(&mut self, chunk: Chunk) -> Result<super::EmbeddedChunk> {
        self.cached_embedder.embed_chunk(chunk)
    }

    /// Embed query text with the model's query prefix applied.
    pub fn embed_query(&mut self, query: &str) -> Result<Vec<f32>> {
        let text = format!("{}{}", self.model_type.query_prefix(), query);
        let text = truncate_to_bytes(&text, DEFAULT_MAX_INPUT_BYTES);
        self.cached_embedder
            .embedder()
            .lock()
            .expect("embedder mutex poisoned")
            .embed_one(text)
    }

    /// Get embedding dimensions.
    pub fn dimensions(&self) -> usize {
        self.cached_embedder.dimensions()
    }

    /// Get model information.
    pub fn model_name(&self) -> &str {
        self.model_type.name()
    }

    /// Get model type.
    pub fn model_type(&self) -> ModelType {
        self.model_type
    }

    /// Get model short name (for storage).
    pub fn model_short_name(&self) -> &str {
        self.model_type.short_name()
    }

    /// Get the resolved batch size this service embeds at.
    pub fn batch_size(&self) -> usize {
        self.cached_embedder.batch_size()
    }

    /// Get cache statistics.
    pub fn cache_stats(&self) -> CacheStats {
        self.cached_embedder.cache().stats()
    }

    /// Clear the cache.
    pub fn clear_cache(&self) {
        self.cached_embedder.clear_cache();
    }

    /// Search for most similar chunks to a query.
    pub fn search<'a>(
        &self,
        query_embedding: &[f32],
        embedded_chunks: &'a [super::EmbeddedChunk],
        limit: usize,
    ) -> Vec<(&'a super::EmbeddedChunk, f32)> {
        let mut results: Vec<_> = embedded_chunks
            .iter()
            .map(|chunk| {
                let similarity = chunk.similarity_to(query_embedding);
                (chunk, similarity)
            })
            .collect();

        results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        results.into_iter().take(limit).collect()
    }
}

impl Default for EmbeddingService {
    fn default() -> Self {
        Self::new().expect("Failed to create default embedding service")
    }
}
