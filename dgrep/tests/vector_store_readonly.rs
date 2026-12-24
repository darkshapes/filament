//! Read-only `VectorStore` opener contract (Stage 5 of the watch plan).
//!
//! A read-only open must not create anything, must require an already-built
//! index (mirroring `FtsStore::open_readonly`), and must serve searches. The
//! write-path guarantee is structural: write methods exist only on the
//! read/write `VectorStore` handle, so a read-only handle cannot call them.

use dgrep::chunker::{Chunk, ChunkKind};
use dgrep::embed::EmbeddedChunk;
use dgrep::vectordb::{ReadStore, VectorStore};
use tempfile::tempdir;

/// Build a small indexed database: two chunks, four dimensions.
fn indexed_db(dir: &std::path::Path) -> std::path::PathBuf {
    let db_path = dir.join("db");
    let mut store = VectorStore::new(&db_path, 4).unwrap();
    store.save_db_metadata("test-model", 4, true).unwrap();
    let chunks = vec![
        EmbeddedChunk::new(
            Chunk::new(
                "fn authenticate() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "auth.rs".to_string(),
            ),
            vec![1.0, 0.0, 0.0, 0.0],
        ),
        EmbeddedChunk::new(
            Chunk::new(
                "fn calculate() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "math.rs".to_string(),
            ),
            vec![0.0, 1.0, 0.0, 0.0],
        ),
    ];
    store.insert_chunks(chunks).unwrap();
    store.build_index().unwrap();
    db_path
}

#[test]
fn read_only_open_of_indexed_db_succeeds_and_searches() {
    let dir = tempdir().unwrap();
    let db_path = indexed_db(dir.path());

    let store = VectorStore::open_readonly(&db_path).unwrap();
    assert!(store.is_indexed());

    let results = store.search(&[0.9, 0.1, 0.0, 0.0], 2).unwrap();
    assert_eq!(results.len(), 2);
    assert!(results[0].content.contains("authenticate"));

    let stats = store.stats().unwrap();
    assert_eq!(stats.total_chunks, 2);
    assert!(stats.indexed);
}

#[test]
fn read_only_open_does_not_create_missing_database() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("nope.db");

    let err = match VectorStore::open_readonly(&missing) {
        Ok(_) => panic!("missing database must not open read-only"),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("not found"),
        "unexpected error: {err}"
    );
    assert!(
        !missing.exists(),
        "read-only open must not create the database directory"
    );
}

#[test]
fn read_only_open_of_unindexed_database_errors() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("db");
    // Created and populated, but never indexed.
    let mut store = VectorStore::new(&db_path, 4).unwrap();
    store
        .insert_chunks(vec![EmbeddedChunk::new(
            Chunk::new(
                "fn test() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "test.rs".to_string(),
            ),
            vec![1.0, 0.0, 0.0, 0.0],
        )])
        .unwrap();
    drop(store);

    let err = match VectorStore::open_readonly(&db_path) {
        Ok(_) => panic!("unindexed database must not open read-only"),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("not built"),
        "unexpected error: {err}"
    );
}

#[test]
fn read_store_supports_the_read_api() {
    // The read/write split is structural: `ReadStore` exposes search, stats,
    // and getters, and no write methods (those exist only on `VectorStore`,
    // so a read-only handle cannot call them - a compile error, not a test).
    // This test pins the read surface a search path actually needs.
    let dir = tempdir().unwrap();
    let db_path = indexed_db(dir.path());

    let store: ReadStore = VectorStore::open_readonly(&db_path).unwrap();
    let _ = store.tracked_files().unwrap();
    let _ = store.find_deleted_files().unwrap();
    let _ = store.get_chunk(0).unwrap();
    let _ = store.file_metadata_stats().unwrap();
}
