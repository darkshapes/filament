// Allow dead code - this is a library with public APIs for future use
#![allow(dead_code)]

pub mod bench;
pub mod cache;
pub mod chunker;
pub mod config;
pub mod database; // NEW: Add database module
pub mod embed;
pub mod file;
pub mod fts;
pub mod index;
#[cfg(feature = "server")]
pub mod mcp;
pub mod output;
pub mod paths;
pub mod rerank;
pub mod search;
#[cfg(feature = "server")]
pub mod server;
pub mod vectordb;
#[cfg(feature = "server")]
pub mod watch;

// Re-export commonly used types
pub use chunker::{Chunk, ChunkKind, Chunker};
pub use config::Config;
pub use database::{CombinedStats, Database, DatabaseManager, DatabaseType};
pub use embed::{CacheStats, EmbeddedChunk, EmbeddingService, ModelType};
pub use file::{FileInfo, FileWalker, Language, WalkStats};
pub use fts::{FtsResult, FtsStore};
pub use vectordb::{SearchResult, StoreStats, VectorStore}; // NEW: Re-export database types
