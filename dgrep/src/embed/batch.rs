use super::embedder::FastEmbedder;
use super::progress;
use crate::chunker::Chunk;
use crate::info_print;
use crate::output::is_verbose;
use anyhow::Result;
use std::sync::{Arc, Mutex};

/// Maximum number of bytes of text sent to the embedding model (documents and queries).
pub(crate) const DEFAULT_MAX_INPUT_BYTES: usize = 24_000;

/// Truncate `text` to at most `max_bytes` bytes, flooring the cut point to a
/// char boundary so UTF-8 sequence doesn't split.
pub(crate) fn truncate_to_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Statistics for embedding operations
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct EmbeddingStats {
    pub total_chunks: usize,
    pub embedded_chunks: usize,
    pub cached_chunks: usize,
    #[allow(dead_code)]
    pub failed_chunks: usize,
    pub total_time_ms: u128,
}

impl EmbeddingStats {
    #[allow(dead_code)]
    pub fn cache_hit_rate(&self) -> f32 {
        if self.total_chunks == 0 {
            return 0.0;
        }
        self.cached_chunks as f32 / self.total_chunks as f32
    }

    #[allow(dead_code)]
    pub fn success_rate(&self) -> f32 {
        if self.total_chunks == 0 {
            return 0.0;
        }
        self.embedded_chunks as f32 / self.total_chunks as f32
    }

    #[allow(dead_code)]
    pub fn chunks_per_second(&self) -> f32 {
        if self.total_time_ms == 0 {
            return 0.0;
        }
        (self.embedded_chunks as f32 / self.total_time_ms as f32) * 1000.0
    }
}

/// Chunk with its embedding
#[derive(Debug, Clone)]
pub struct EmbeddedChunk {
    pub chunk: Chunk,
    pub embedding: Vec<f32>,
}

impl EmbeddedChunk {
    pub fn new(chunk: Chunk, embedding: Vec<f32>) -> Self {
        Self { chunk, embedding }
    }

    /// Calculate cosine similarity with another embedded chunk
    pub fn similarity(&self, other: &EmbeddedChunk) -> f32 {
        cosine_similarity(&self.embedding, &other.embedding)
    }

    /// Calculate cosine similarity with a query embedding
    pub fn similarity_to(&self, query_embedding: &[f32]) -> f32 {
        cosine_similarity(&self.embedding, query_embedding)
    }
}

/// Batch processor for embedding chunks efficiently
pub struct BatchEmbedder {
    pub embedder: Arc<Mutex<FastEmbedder>>,
    batch_size: usize,
}

impl BatchEmbedder {
    /// Create a batch embedder that slices chunks at `batch_size`.
    ///
    /// The size is required and comes from the resolved [`super::BatchPlan`]: a
    /// hard-coded default here would cap the ORT batch below what the config, the
    /// environment, or the adaptive equation asked for.
    ///
    /// [`super::BatchPlan`]: super::batching::BatchPlan
    pub fn new(embedder: Arc<Mutex<FastEmbedder>>, batch_size: usize) -> Self {
        assert!(batch_size >= 1, "batch size must be at least 1");
        Self {
            embedder,
            batch_size,
        }
    }

    /// The mini-batch size this embedder slices chunks at.
    pub fn batch_size(&self) -> usize {
        self.batch_size
    }

    /// Embed a batch of chunks, advancing the shared progress bar per batch
    /// (or printing batch lines in verbose mode). The bar itself is owned by
    /// the caller; `progress::set_position` is a no-op when none is installed.
    pub fn embed_chunks(&mut self, chunks: Vec<Chunk>) -> Result<Vec<EmbeddedChunk>> {
        if chunks.is_empty() {
            return Ok(Vec::new());
        }

        let total = chunks.len();
        info_print!(
            "Embedding {} chunks (batch size: {})...",
            total,
            self.batch_size
        );

        let start = std::time::Instant::now();
        let batch_count = total.div_ceil(self.batch_size);

        let embedded_chunks = self.embed_in_batches(&chunks, batch_count)?;

        let elapsed = start.elapsed();
        info_print!(
            "Embedded {} chunks in {:.2}s ({:.1} chunks/sec)",
            total,
            elapsed.as_secs_f32(),
            total as f32 / elapsed.as_secs_f32()
        );

        Ok(embedded_chunks)
    }

    /// Embed `chunks` in batches of `self.batch_size`, in input order.
    fn embed_in_batches(
        &mut self,
        chunks: &[Chunk],
        batch_count: usize,
    ) -> Result<Vec<EmbeddedChunk>> {
        let mut embedded_chunks = Vec::with_capacity(chunks.len());
        for (batch_idx, chunk_batch) in chunks.chunks(self.batch_size).enumerate() {
            let batch_start = batch_idx * self.batch_size;
            let batch_end = batch_start + chunk_batch.len();

            if is_verbose() {
                println!(
                    "   Batch {}/{}: chunks {}-{}",
                    batch_idx + 1,
                    batch_count,
                    batch_start + 1,
                    batch_end
                );
            } else {
                progress::set_message(format!(
                    "batch {}/{} · chunks {}-{}",
                    batch_idx + 1,
                    batch_count,
                    batch_start + 1,
                    batch_end
                ));
            }

            // Prepare texts for embedding
            let texts: Vec<String> = chunk_batch
                .iter()
                .map(|chunk| self.prepare_text(chunk))
                .collect();

            // Generate embeddings
            let embeddings = self
                .embedder
                .lock()
                .expect("embedder mutex poisoned")
                .embed_batch(texts)?;

            // Combine chunks with embeddings
            for (chunk, embedding) in chunk_batch.iter().zip(embeddings) {
                embedded_chunks.push(EmbeddedChunk::new(chunk.clone(), embedding));
            }

            progress::set_position(batch_end as u64);
        }
        Ok(embedded_chunks)
    }

    /// Embed a single chunk
    pub fn embed_chunk(&mut self, chunk: Chunk) -> Result<EmbeddedChunk> {
        let text = self.prepare_text(&chunk);
        let embedding = self
            .embedder
            .lock()
            .expect("embedder mutex poisoned")
            .embed_one(&text)?;
        Ok(EmbeddedChunk::new(chunk, embedding))
    }

    /// Prepare chunk text for embedding (capped at [`DEFAULT_MAX_INPUT_BYTES`])
    ///
    /// Combines different chunk metadata for better embeddings:
    /// - Context breadcrumbs
    /// - Signature (if available)
    /// - Docstring (if available)
    /// - Content
    fn prepare_text(&self, chunk: &Chunk) -> String {
        let prefix = self
            .embedder
            .lock()
            .expect("embedder mutex poisoned")
            .model_type()
            .document_prefix();
        prepare_text_with_prefix(chunk, prefix)
    }

    /// Get embedding dimensions
    pub fn dimensions(&self) -> usize {
        self.embedder
            .lock()
            .expect("embedder mutex poisoned")
            .dimensions()
    }

    /// Get embedder (locks mutex and returns copy of embedder for reading)
    pub fn embedder_info(&self) -> (String, usize) {
        let embedder = self.embedder.lock().expect("embedder mutex poisoned");
        (embedder.model_name().to_string(), embedder.dimensions())
    }
}

/// Prepare chunk text for embedding with a model-specific document prefix.
///
/// Combines context breadcrumbs, signature, docstring, and content into a
/// single string capped at [`DEFAULT_MAX_INPUT_BYTES`].
pub(crate) fn prepare_text_with_prefix(chunk: &Chunk, prefix: &str) -> String {
    let mut parts = Vec::new();

    if !chunk.context.is_empty() {
        let context = chunk.context.join(" > ");
        parts.push(format!("Context: {}", context));
    }

    if let Some(sig) = &chunk.signature {
        parts.push(format!("Signature: {}", sig));
    }

    if let Some(doc) = &chunk.docstring {
        let cleaned = clean_docstring(doc);
        if !cleaned.is_empty() {
            parts.push(format!("Documentation: {}", cleaned));
        }
    }

    parts.push(format!("Code:\n{}", chunk.content));

    truncate_to_bytes(
        &format!("{}{}", prefix, parts.join("\n")),
        DEFAULT_MAX_INPUT_BYTES,
    )
    .to_string()
}

/// Clean docstring by removing comment markers
pub(crate) fn clean_docstring(doc: &str) -> String {
    // First handle triple-quoted strings and JSDoc as special cases
    let cleaned = if let Some(stripped) = doc
        .strip_prefix("\"\"\"")
        .and_then(|s| s.strip_suffix("\"\"\""))
    {
        stripped
    } else if let Some(stripped) = doc.strip_prefix("'''").and_then(|s| s.strip_suffix("'''")) {
        stripped
    } else if let Some(stripped) = doc.strip_prefix("/**").and_then(|s| s.strip_suffix("*/")) {
        stripped
    } else {
        doc
    };

    cleaned
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            // Remove common comment markers
            trimmed
                .strip_prefix("///")
                .or_else(|| trimmed.strip_prefix("//!"))
                .or_else(|| trimmed.strip_prefix("//"))
                .or_else(|| trimmed.strip_prefix("*"))
                .or_else(|| trimmed.strip_prefix("\""))
                .unwrap_or(trimmed)
                .trim()
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Calculate cosine similarity between two vectors
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }

    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let mag_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let mag_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();

    if mag_a == 0.0 || mag_b == 0.0 {
        return 0.0;
    }

    dot / (mag_a * mag_b)
}
