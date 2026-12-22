pub mod chunker;
pub mod database; // NEW: Add database module
pub mod embed;
pub mod file;
pub mod fts;
pub mod index;
pub mod output;
pub mod paths;
pub mod rerank;
#[cfg(feature = "watch")]
pub mod daemon;
pub mod sync;
pub mod vectordb;
#[cfg(feature = "watch")]
pub mod watch;

// Re-export commonly used types
pub use chunker::{Chunk, ChunkKind, Chunker};
pub use database::{CombinedStats, Database, DatabaseManager, DatabaseType};
pub use embed::{CacheStats, EmbeddedChunk, EmbeddingService, ModelType};
pub use file::{FileInfo, FileWalker, Language, WalkStats};
pub use fts::{FtsResult, FtsStore};
pub use vectordb::{SearchResult, StoreStats, VectorStore}; // NEW: Re-export database types
