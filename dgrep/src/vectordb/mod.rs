mod store;
mod types;

#[cfg(test)]
#[path = "../../tests/internal/vectordb_tests.rs"]
mod tests;

pub use store::{ReadStore, VectorStore};
pub use types::{
    ChunkMetadata, DbMetadata, FileMeta, FileStat, ReindexDecision, SearchResult, StoreStats,
    SCHEMA_VERSION,
};
