//! Embedding models, batch sizing, and the caching layer.
//!
//! A process loads at most one ONNX session: build an [`EmbeddingService`] and
//! share it, rather than constructing an embedder per call site. The load banner
//! is one-shot for the same reason: see [`first_load`] and [`reset_announcement`],
//! whose reset exists for tests.

mod announce;
mod batch;
mod batching;
mod cache;
mod embedder;
pub mod progress;
pub mod providers;
mod service;

#[cfg(test)]
#[path = "../../tests/internal/embed_tests.rs"]
mod tests;

pub use announce::{first_load, reset as reset_announcement};
pub use batch::{BatchEmbedder, EmbeddedChunk};
pub use batching::{
    adaptive_batch_size, available_memory_mb, resolve_batch_plan, BatchPlan, BatchSource,
    BatchTuning, BATCH_SIZE_ENV,
};
pub use cache::{CacheStats, CachedBatchEmbedder};
pub use embedder::{FastEmbedder, ModelType, PREFIX_VERSION};
pub use service::EmbeddingService;
