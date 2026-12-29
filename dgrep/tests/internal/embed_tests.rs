// SPDX-License-Identifier: blessing

//! Internal tests for the `embed` module.
//!
//! Included from `embed/mod.rs` via `#[path]`, so tests keep access to
//! private module items (`truncate_to_bytes`, `clean_docstring`,
//! `prepare_text_with_prefix`, `CachedBatchEmbedder::cache`).

use crate::chunker::{Chunk, ChunkKind};
use crate::embed::batch::{
    clean_docstring, prepare_text_with_prefix, truncate_to_bytes, BatchEmbedder, EmbeddedChunk,
    EmbeddingStats, DEFAULT_MAX_INPUT_BYTES,
};
use crate::embed::batching::{
    adaptive_batch_size, available_memory_mb, resolve_batch_plan, BatchPlan, BatchSource,
    BatchTuning,
};
use crate::embed::cache::{CachedBatchEmbedder, EmbeddingCache};
use crate::embed::embedder::{FastEmbedder, ModelType};
use crate::embed::progress;
use crate::embed::service::EmbeddingService;
use std::sync::{Arc, Mutex};

#[test]
fn test_model_prefixes() {
    // Symmetric models: no prefixes
    assert_eq!(ModelType::AllMiniLML6V2Q.query_prefix(), "");
    assert_eq!(ModelType::AllMiniLML6V2Q.document_prefix(), "");
    assert_eq!(ModelType::JinaEmbeddingsV2BaseCode.query_prefix(), "");

    // Nomic: both sides prefixed
    assert_eq!(
        ModelType::NomicEmbedTextV15.query_prefix(),
        "search_query: "
    );
    assert_eq!(
        ModelType::NomicEmbedTextV15.document_prefix(),
        "search_document: "
    );

    // E5: query/passage
    assert_eq!(ModelType::MultilingualE5Small.query_prefix(), "query: ");
    assert_eq!(
        ModelType::MultilingualE5Small.document_prefix(),
        "passage: "
    );

    // BGE: query instruction only, documents unchanged
    assert!(!ModelType::BGESmallENV15.query_prefix().is_empty());
    assert_eq!(ModelType::BGESmallENV15.document_prefix(), "");

    // EmbeddingGemma: fastembed has no task-prefix injection, stay symmetric
    assert_eq!(ModelType::EmbeddingGemma300M.query_prefix(), "");
    assert_eq!(ModelType::EmbeddingGemma300M.document_prefix(), "");
    assert_eq!(ModelType::EmbeddingGemma300MQ4.document_prefix(), "");
}

#[test]
fn test_model_type_dimensions() {
    // 384 dimension models
    assert_eq!(ModelType::BGESmallENV15.dimensions(), 384);
    assert_eq!(ModelType::BGESmallENV15Q.dimensions(), 384);
    assert_eq!(ModelType::AllMiniLML6V2.dimensions(), 384);
    assert_eq!(ModelType::AllMiniLML6V2Q.dimensions(), 384);
    assert_eq!(ModelType::AllMiniLML12V2.dimensions(), 384);
    assert_eq!(ModelType::MultilingualE5Small.dimensions(), 384);
    // 768 dimension models
    assert_eq!(ModelType::BGEBaseENV15.dimensions(), 768);
    assert_eq!(ModelType::NomicEmbedTextV1.dimensions(), 768);
    assert_eq!(ModelType::NomicEmbedTextV15.dimensions(), 768);
    assert_eq!(ModelType::JinaEmbeddingsV2BaseCode.dimensions(), 768);
    assert_eq!(ModelType::EmbeddingGemma300M.dimensions(), 768);
    assert_eq!(ModelType::EmbeddingGemma300MQ4.dimensions(), 768);
    // 1024 dimension models
    assert_eq!(ModelType::BGELargeENV15.dimensions(), 1024);
    assert_eq!(ModelType::MxbaiEmbedLargeV1.dimensions(), 1024);
    assert_eq!(ModelType::ModernBertEmbedLarge.dimensions(), 1024);
}

#[test]
fn test_model_type_names() {
    assert_eq!(ModelType::BGESmallENV15.name(), "BAAI/bge-small-en-v1.5");
    assert_eq!(
        ModelType::AllMiniLML6V2.name(),
        "sentence-transformers/all-MiniLM-L6-v2"
    );
    assert_eq!(
        ModelType::JinaEmbeddingsV2BaseCode.name(),
        "jinaai/jina-embeddings-v2-base-code"
    );
    assert_eq!(
        ModelType::EmbeddingGemma300M.name(),
        "onnx-community/embeddinggemma-300m-ONNX"
    );
}

#[test]
fn test_default_model() {
    let model = ModelType::default();
    assert_eq!(model, ModelType::AllMiniLML6V2Q);
    assert_eq!(model.dimensions(), 384);
}

#[test]
fn test_all_models() {
    let all = ModelType::all();
    assert_eq!(all.len(), 18);
}

#[test]
fn test_from_str() {
    assert_eq!(
        ModelType::parse("bge-small"),
        Some(ModelType::BGESmallENV15)
    );
    assert_eq!(
        ModelType::parse("jina-code"),
        Some(ModelType::JinaEmbeddingsV2BaseCode)
    );
    assert_eq!(
        ModelType::parse("minilm-l6-q"),
        Some(ModelType::AllMiniLML6V2Q)
    );
    assert_eq!(
        ModelType::parse("gemma-300m"),
        Some(ModelType::EmbeddingGemma300M)
    );
    assert_eq!(
        ModelType::parse("gemma-300m-q4"),
        Some(ModelType::EmbeddingGemma300MQ4)
    );
    assert_eq!(ModelType::parse("unknown"), None);
}

#[test]
fn test_is_quantized() {
    assert!(ModelType::AllMiniLML6V2Q.is_quantized());
    assert!(ModelType::BGESmallENV15Q.is_quantized());
    assert!(!ModelType::BGESmallENV15.is_quantized());
    assert!(!ModelType::JinaEmbeddingsV2BaseCode.is_quantized());
    assert!(ModelType::EmbeddingGemma300MQ4.is_quantized());
    assert!(!ModelType::EmbeddingGemma300M.is_quantized());
}

#[test]
#[ignore] // Requires downloading model
fn test_embedder_creation() {
    let embedder = FastEmbedder::new();
    assert!(embedder.is_ok());

    let embedder = embedder.unwrap();
    assert_eq!(embedder.dimensions(), 384);
}

#[test]
#[ignore] // Requires model
fn test_embed_single_text() {
    let mut embedder = FastEmbedder::new().unwrap();
    let embedding = embedder.embed_one("Hello, 世界!").unwrap();

    assert_eq!(embedding.len(), 384);
    // Check embedding is normalized (roughly unit length)
    let magnitude: f32 = embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((magnitude - 1.0).abs() < 0.1);
}

#[test]
#[ignore] // Requires model
fn test_embed_batch() {
    let mut embedder = FastEmbedder::new().unwrap();
    let texts = vec![
        "Hello, 世界!".to_string(),
        "Rust is awesome".to_string(),
        "Code search with AI".to_string(),
    ];

    let embeddings = embedder.embed_batch(texts).unwrap();

    assert_eq!(embeddings.len(), 3);
    for embedding in embeddings {
        assert_eq!(embedding.len(), 384);
    }
}

#[test]
#[ignore] // Requires model
fn test_semantic_similarity() {
    let mut embedder = FastEmbedder::new().unwrap();

    let text1 = "The quick brown fox jumps over the lazy dog";
    let text2 = "A fast auburn fox leaps over a sleepy canine";
    let text3 = "Python is a programming language";

    let emb1 = embedder.embed_one(text1).unwrap();
    let emb2 = embedder.embed_one(text2).unwrap();
    let emb3 = embedder.embed_one(text3).unwrap();

    // Cosine similarity
    let sim_1_2 = cosine_similarity(&emb1, &emb2);
    let sim_1_3 = cosine_similarity(&emb1, &emb3);

    // Similar texts should have higher similarity
    assert!(sim_1_2 > sim_1_3);
    assert!(sim_1_2 > 0.7); // Should be quite similar
}

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let mag_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let mag_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    dot / (mag_a * mag_b)
}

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

    let text = prepare_text_with_prefix(&chunk, "");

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

#[test]
fn test_cache_creation() {
    let cache = EmbeddingCache::new();
    assert_eq!(cache.len(), 0);
    assert!(cache.is_empty());
}

#[test]
fn test_cache_put_get() {
    let cache = EmbeddingCache::new();

    let chunk = Chunk::new(
        "fn test() {}".to_string(),
        0,
        1,
        ChunkKind::Function,
        "test.rs".to_string(),
    );

    let embedding = vec![1.0, 2.0, 3.0];

    // Initially not in cache
    assert!(cache.get(&chunk).is_none());

    // Put in cache
    cache.put(&chunk, embedding.clone());

    // Now should be in cache
    assert!(cache.contains(&chunk));
    let retrieved = cache.get(&chunk).unwrap();
    assert_eq!(retrieved, embedding);

    assert_eq!(cache.len(), 1);
}

#[test]
fn test_cache_stats() {
    let cache = EmbeddingCache::new();

    let chunk1 = Chunk::new(
        "fn test1() {}".to_string(),
        0,
        1,
        ChunkKind::Function,
        "test.rs".to_string(),
    );

    let chunk2 = Chunk::new(
        "fn test2() {}".to_string(),
        2,
        3,
        ChunkKind::Function,
        "test.rs".to_string(),
    );

    cache.put(&chunk1, vec![1.0, 2.0, 3.0]);

    // Hit
    cache.get(&chunk1);

    // Miss
    cache.get(&chunk2);

    // Hit
    cache.get(&chunk1);

    let stats = cache.stats();
    assert_eq!(stats.hits, 2);
    assert_eq!(stats.misses, 1);
    assert_eq!(stats.total_requests(), 3);
    assert!((stats.hit_rate() - 0.666).abs() < 0.01);
}

#[test]
fn test_cache_clear() {
    let cache = EmbeddingCache::new();

    let chunk = Chunk::new(
        "fn test() {}".to_string(),
        0,
        1,
        ChunkKind::Function,
        "test.rs".to_string(),
    );

    cache.put(&chunk, vec![1.0, 2.0, 3.0]);
    assert_eq!(cache.len(), 1);

    cache.clear();
    assert_eq!(cache.len(), 0);
    assert!(cache.is_empty());
}

#[test]
fn test_embedded_chunk_put() {
    let cache = EmbeddingCache::new();

    let chunk = Chunk::new(
        "fn test() {}".to_string(),
        0,
        1,
        ChunkKind::Function,
        "test.rs".to_string(),
    );

    let embedded = EmbeddedChunk::new(chunk.clone(), vec![1.0, 2.0, 3.0]);

    cache.put_embedded(&embedded);

    assert!(cache.contains(&chunk));
    let retrieved = cache.get(&chunk).unwrap();
    assert_eq!(retrieved, vec![1.0, 2.0, 3.0]);
}

#[test]
fn test_cache_deduplication() {
    let cache = EmbeddingCache::new();

    // Same content = same hash
    let chunk1 = Chunk::new(
        "fn test() {}".to_string(),
        0,
        1,
        ChunkKind::Function,
        "test.rs".to_string(),
    );

    let chunk2 = Chunk::new(
        "fn test() {}".to_string(),
        10,
        11,
        ChunkKind::Function,
        "other.rs".to_string(),
    );

    // Both should have same hash
    assert_eq!(chunk1.hash, chunk2.hash);

    // Put with chunk1
    cache.put(&chunk1, vec![1.0, 2.0, 3.0]);

    // Should be able to retrieve with chunk2 (same content hash)
    assert!(cache.contains(&chunk2));
    let retrieved = cache.get(&chunk2).unwrap();
    assert_eq!(retrieved, vec![1.0, 2.0, 3.0]);
}

#[test]
// All-cached input must finish the bar without touching the model.
fn test_all_cached_finishes_bar_without_model() {
    progress::stop();

    let chunk = Chunk::new(
        "fn cached_fn() {}".to_string(),
        0,
        1,
        ChunkKind::Function,
        "test.rs".to_string(),
    );
    let chunks = vec![chunk.clone(), chunk.clone()];

    // A BatchEmbedder needs a FastEmbedder; the model is cached locally,
    // and even if it were absent the cache path below never embeds.
    let embedder = match FastEmbedder::new() {
        Ok(e) => Arc::new(Mutex::new(e)),
        Err(e) => {
            eprintln!("skipping: embedding model not available: {e}");
            return;
        }
    };
    let mut cached = CachedBatchEmbedder::new(BatchEmbedder::new(embedder, 2));
    cached.cache.put(&chunk, vec![0.0; 4]);

    let embedded = cached.embed_chunks(chunks).unwrap();
    assert_eq!(embedded.len(), 2);
    // Bar slot must be clear after embed_chunks returns.
    assert!(progress::slot_is_empty_for_test());
}

const DEFAULTS: BatchTuning = BatchTuning {
    batching_size: None,
    adaptive_batch_min: 64,
    adaptive_batch_factor: 2,
};

#[test]
fn env_beats_config_beats_adaptive() {
    let tuning = BatchTuning {
        batching_size: Some(300),
        ..DEFAULTS
    };
    // 128 GB, 384 dims: the adaptive value differs from both fixed values.
    let adaptive = adaptive_batch_size(&tuning, 384, Some(131_072));
    assert_ne!(adaptive, 300);
    assert_ne!(adaptive, 128);

    let plan = resolve_batch_plan(&tuning, 384, Some("128"), Some(131_072));
    assert_eq!(
        plan,
        BatchPlan {
            size: 128,
            source: BatchSource::Env
        }
    );

    let plan = resolve_batch_plan(&tuning, 384, None, Some(131_072));
    assert_eq!(
        plan,
        BatchPlan {
            size: 300,
            source: BatchSource::Config
        }
    );

    let plan = resolve_batch_plan(&DEFAULTS, 384, None, Some(131_072));
    assert_eq!(plan.source, BatchSource::Adaptive);
}

#[test]
fn invalid_env_falls_back_with_warning() {
    for bad in ["", "abc", "0", "-4", "1.5"] {
        let plan = resolve_batch_plan(&DEFAULTS, 384, Some(bad), Some(131_072));
        assert_eq!(
            plan.source,
            BatchSource::Adaptive,
            "{bad:?} must not resolve to Env"
        );
        assert!(plan.size >= 1);
    }
}

#[test]
fn equation_grows_with_ram_and_shrinks_with_dims() {
    let big_ram = adaptive_batch_size(&DEFAULTS, 384, Some(131_072)); // 128 GB
    let small_ram = adaptive_batch_size(&DEFAULTS, 384, Some(4_096)); // 4 GB
    assert!(big_ram > small_ram, "{big_ram} must exceed {small_ram}");

    let small_dims = adaptive_batch_size(&DEFAULTS, 384, Some(131_072));
    let large_dims = adaptive_batch_size(&DEFAULTS, 1024, Some(131_072));
    assert!(
        large_dims <= small_dims,
        "{large_dims} must not exceed {small_dims}"
    );

    // 128 GB box with 384 dims must beat the old hardcoded 256 cap.
    assert!(
        big_ram > 256,
        "128 GB must yield batch > 256, got {big_ram}"
    );
}

#[test]
fn clamps_at_min_and_hard_max() {
    // 1 MB with 1024 dims: degenerate ratio, scale floors at 1 => base size.
    let tiny = adaptive_batch_size(&DEFAULTS, 1024, Some(1));
    assert_eq!(tiny, 128);

    // Absurd memory with 1024 dims: scale term huge, hard_max caps it.
    let huge = adaptive_batch_size(&DEFAULTS, 1024, Some(u64::MAX / 8));
    assert_eq!(huge, 512);

    let wide = BatchTuning {
        adaptive_batch_min: 400,
        adaptive_batch_factor: 4,
        ..DEFAULTS
    };
    let capped = adaptive_batch_size(&wide, 1024, Some(u64::MAX / 8));
    assert_eq!(capped, 1600, "hard_max must be min * factor when larger");
}

#[test]
fn factor_one_is_flat() {
    let flat = BatchTuning {
        adaptive_batch_min: 64,
        adaptive_batch_factor: 1,
        ..DEFAULTS
    };
    // factor = 1: hard_max is 512, so every result must be <= 64 * 1 * scale
    // clamped; with min = factor the equation stays at or above min but the
    // hard_max ceiling keeps it bounded.
    for mb in [1_024u64, 4_096] {
        assert_eq!(adaptive_batch_size(&flat, 384, Some(mb)), 64);
    }
}

#[test]
fn none_available_mb_uses_min_times_factor() {
    assert_eq!(adaptive_batch_size(&DEFAULTS, 384, None), 128);
    let plan = resolve_batch_plan(&DEFAULTS, 384, None, None);
    assert_eq!(
        plan,
        BatchPlan {
            size: 128,
            source: BatchSource::Adaptive
        }
    );
}

#[test]
fn available_memory_mb_returns_sane_value() {
    let mb = available_memory_mb().expect("sysinfo must report memory here");
    assert!(mb >= 64, "{mb} MB is implausibly low");
}

#[test]
fn test_model_type_default() {
    let model = ModelType::default();
    assert_eq!(model.dimensions(), 384);
}

#[test]
#[ignore] // Requires model download
fn test_embedding_service_creation() {
    let service = EmbeddingService::new();
    assert!(service.is_ok());

    let service = service.unwrap();
    assert_eq!(service.dimensions(), 384);
}

#[test]
#[ignore] // Requires model
fn test_embed_query() {
    let mut service = EmbeddingService::new().unwrap();
    let query_embedding = service.embed_query("find authentication code").unwrap();

    assert_eq!(query_embedding.len(), 384);
}

#[test]
#[ignore] // Requires model
fn test_embed_chunks_with_cache() {
    let mut service = EmbeddingService::new().unwrap();

    let chunks = vec![
        Chunk::new(
            "fn authenticate(user: &str) -> bool { true }".to_string(),
            0,
            1,
            ChunkKind::Function,
            "auth.rs".to_string(),
        ),
        Chunk::new(
            "fn hash_password(pwd: &str) -> String { pwd.to_string() }".to_string(),
            2,
            3,
            ChunkKind::Function,
            "auth.rs".to_string(),
        ),
    ];

    // First embedding - no cache
    let embedded1 = service.embed_chunks(chunks.clone()).unwrap();
    assert_eq!(embedded1.len(), 2);

    let stats1 = service.cache_stats();
    assert_eq!(stats1.size, 2);

    // Second embedding - should hit cache
    let embedded2 = service.embed_chunks(chunks.clone()).unwrap();
    assert_eq!(embedded2.len(), 2);

    let stats2 = service.cache_stats();
    assert!(stats2.hit_rate() > 0.0);
}

#[test]
#[ignore] // Requires model
fn test_search() {
    let mut service = EmbeddingService::new().unwrap();

    let chunks = vec![
Chunk::new(
"fn authenticate(user: &str) -> bool { check_credentials(user) }".to_string(),
0,
1,
ChunkKind::Function,
"auth.rs".to_string(),
),
Chunk::new(
"fn calculate_fibonacci(n: u32) -> u32 { if n <= 1 { n } else { calculate_fibonacci(n-1) + calculate_fibonacci(n-2) } }".to_string(),
0,
1,
ChunkKind::Function,
"math.rs".to_string(),
),
Chunk::new(
"fn hash_password(password: &str) -> String { sha256(password) }".to_string(),
2,
3,
ChunkKind::Function,
"auth.rs".to_string(),
),
];

    let embedded = service.embed_chunks(chunks).unwrap();

    // Search for authentication related code
    let query = "authentication and password hashing";
    let query_embedding = service.embed_query(query).unwrap();

    let results = service.search(&query_embedding, &embedded, 2);

    assert_eq!(results.len(), 2);
    // First two results should be auth-related (higher similarity)
    assert!(results[0].0.chunk.path.contains("auth"));
    assert!(results[0].1 > results[1].1); // Scores should be descending
}
