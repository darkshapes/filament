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
        let mut parts = Vec::new();

        // Model-specific document prefix (e.g. "search_document: " for Nomic)
        let prefix = self
            .embedder
            .lock()
            .expect("embedder mutex poisoned")
            .model_type()
            .document_prefix();

        // Add context breadcrumbs (e.g., "File: main.rs > Class: Server")
        if !chunk.context.is_empty() {
            let context = chunk.context.join(" > ");
            parts.push(format!("Context: {}", context));
        }

        // Add signature if available (e.g., "fn process(data: Vec<T>) -> Result<T>")
        if let Some(sig) = &chunk.signature {
            parts.push(format!("Signature: {}", sig));
        }

        // Add docstring if available
        if let Some(doc) = &chunk.docstring {
            // Clean up docstring
            let cleaned = clean_docstring(doc);
            if !cleaned.is_empty() {
                parts.push(format!("Documentation: {}", cleaned));
            }
        }

        // Add main content
        parts.push(format!("Code:\n{}", chunk.content));

        truncate_to_bytes(
            &format!("{}{}", prefix, parts.join("\n")),
            DEFAULT_MAX_INPUT_BYTES,
        )
        .to_string()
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

/// Clean docstring by removing comment markers
fn clean_docstring(doc: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::ChunkKind;

    #[test]
    fn test_embedding_stats() {
        let stats = EmbeddingStats {
            total_chunks: 100,
            embedded_chunks: 80,
            cached_chunks: 20,
            failed_chunks: 0,
            total_time_ms: 1000,
        };

        assert_eq!(stats.cache_hit_rate(), 0.2);
        assert_eq!(stats.success_rate(), 0.8);
        assert_eq!(stats.chunks_per_second(), 80.0);
    }

    #[test]
    fn test_truncate_short_input_untouched() {
        let s = "fn short() {}";
        assert_eq!(truncate_to_bytes(s, DEFAULT_MAX_INPUT_BYTES), s);
    }

    #[test]
    fn test_truncate_caps_oversized_input_on_char_boundary() {
        let s = "a".repeat(30_000);
        let t = truncate_to_bytes(&s, DEFAULT_MAX_INPUT_BYTES);
        assert!(t.len() <= DEFAULT_MAX_INPUT_BYTES);
        assert_eq!(t.len(), DEFAULT_MAX_INPUT_BYTES);
        assert!(s.is_char_boundary(DEFAULT_MAX_INPUT_BYTES));
    }

    #[test]
    fn test_truncate_multibyte_char_straddling_boundary_is_not_split() {
        // 2-byte chars fill up to the cap exactly, then a 3-byte char straddles it.
        let mut s = String::new();
        while s.len() < DEFAULT_MAX_INPUT_BYTES - 2 {
            s.push('é');
        }
        s.push('世'); // 3 bytes; straddles the 24000-byte boundary
        s.push_str(&"x".repeat(100));
        let t = truncate_to_bytes(&s, DEFAULT_MAX_INPUT_BYTES);
        assert!(t.len() <= DEFAULT_MAX_INPUT_BYTES);
        assert!(s.is_char_boundary(t.len()));
        assert!(
            !t.contains('世'),
            "cut must land before the straddling char"
        );
        assert_eq!(t, &s[..DEFAULT_MAX_INPUT_BYTES - 2]);
    }

    #[test]
    fn test_clean_docstring() {
        let rust_doc = "/// This is a doc comment\n/// with multiple lines";
        assert_eq!(
            clean_docstring(rust_doc),
            "This is a doc comment with multiple lines"
        );

        let python_doc = "\"\"\"This is a Python docstring\"\"\"";
        assert_eq!(clean_docstring(python_doc), "This is a Python docstring");

        let jsdoc = "/**\n * JSDoc comment\n * with multiple lines\n */";
        assert_eq!(clean_docstring(jsdoc), "JSDoc comment with multiple lines");
    }

    #[test]
    fn test_prepare_text() {
        let embedder = Arc::new(Mutex::new(FastEmbedder::new().unwrap_or_else(|_| {
            // For tests, create a mock if real embedder fails
            panic!("Cannot create embedder in test");
        })));

        let batch = BatchEmbedder::new(embedder, 32);

        let mut chunk = Chunk::new(
            "fn test() { println!(\"test\"); }".to_string(),
            0,
            1,
            ChunkKind::Function,
            "test.rs".to_string(),
        );
        chunk.context = vec!["File: test.rs".to_string(), "Function: test".to_string()];
        chunk.signature = Some("fn test()".to_string());
        chunk.docstring = Some("/// Test function".to_string());

        let text = batch.prepare_text(&chunk);

        assert!(text.contains("Context: File: test.rs > Function: test"));
        assert!(text.contains("Signature: fn test()"));
        assert!(text.contains("Documentation: Test function"));
        assert!(text.contains("Code:"));
    }

    #[test]
    fn test_cosine_similarity() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![1.0, 0.0, 0.0];
        assert!((cosine_similarity(&a, &b) - 1.0).abs() < 0.001);

        let c = vec![1.0, 0.0, 0.0];
        let d = vec![0.0, 1.0, 0.0];
        assert!((cosine_similarity(&c, &d) - 0.0).abs() < 0.001);

        let e = vec![1.0, 1.0, 0.0];
        let f = vec![1.0, 0.0, 0.0];
        let sim = cosine_similarity(&e, &f);
        assert!(sim > 0.7 && sim < 0.72); // Should be ~1/sqrt(2)
    }

    #[test]
    // Uses the real (cached) default model; skipped when the model is absent.
    fn test_embed_chunks_preserves_order_without_bar() {
        progress::stop(); // no bar installed; progress calls must be no-ops
        let Ok(embedder) = FastEmbedder::new() else {
            eprintln!("skipping: embedding model not available");
            return;
        };
        let mut batch = BatchEmbedder::new(Arc::new(Mutex::new(embedder)), 2);

        let chunks: Vec<Chunk> = (0..5)
            .map(|i| {
                Chunk::new(
                    format!("fn marker_{i}() {{ {i} }}"),
                    i,
                    i + 1,
                    ChunkKind::Function,
                    "order.rs".to_string(),
                )
            })
            .collect();

        let embedded = batch.embed_chunks(chunks).unwrap();
        assert_eq!(embedded.len(), 5);
        for (i, ec) in embedded.iter().enumerate() {
            assert!(
                ec.chunk.content.contains(&format!("marker_{i}")),
                "chunk {i} out of order: {}",
                ec.chunk.content
            );
        }
    }

    #[test]
    #[ignore] // Requires model
    fn test_batch_embedder() {
        let embedder = Arc::new(Mutex::new(FastEmbedder::new().unwrap()));
        let mut batch = BatchEmbedder::new(embedder, 2);

        let chunks = vec![
            Chunk::new(
                "fn main() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "test.rs".to_string(),
            ),
            Chunk::new(
                "struct Point { x: i32, y: i32 }".to_string(),
                2,
                3,
                ChunkKind::Struct,
                "test.rs".to_string(),
            ),
        ];

        let embedded = batch.embed_chunks(chunks).unwrap();
        assert_eq!(embedded.len(), 2);

        for emb_chunk in &embedded {
            assert_eq!(emb_chunk.embedding.len(), 384);
        }
    }
}
