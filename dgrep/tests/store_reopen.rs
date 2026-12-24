//! Repro for the "index IS built but search says otherwise" report.
//!
//! Both tests open LMDB, so they need real SysV semaphores: run unsandboxed
//! (`cargo test -p dgrep --test store_reopen`).

use dgrep::chunker::{Chunk, ChunkKind};
use dgrep::embed::EmbeddedChunk;
use dgrep::vectordb::VectorStore;
use tempfile::tempdir;

fn chunk(content: &str, path: &str, vector: Vec<f32>) -> EmbeddedChunk {
    EmbeddedChunk::new(
        Chunk::new(
            content.to_string(),
            0,
            1,
            ChunkKind::Function,
            path.to_string(),
        ),
        vector,
    )
}

#[test]
fn delete_then_insert_stays_searchable_after_reopen() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("db");

    {
        let mut store = VectorStore::new(&db_path, 4).unwrap();
        store
            .insert_chunks_with_ids(vec![chunk("fn a() {}", "a.rs", vec![1.0, 0.0, 0.0, 0.0])])
            .unwrap();
        store.build_index().unwrap();
    }

    // Second session: replace the chunk, as `sync` does on a file edit.
    {
        let mut store = VectorStore::new(&db_path, 4).unwrap();
        store.delete_chunks(&[0]).unwrap();
        store
            .insert_chunks_with_ids(vec![chunk("fn b() {}", "b.rs", vec![0.0, 1.0, 0.0, 0.0])])
            .unwrap();
        store.build_index().unwrap();
    }

    // Third session: read-only open must succeed and find the new chunk.
    let store = VectorStore::open_readonly(&db_path).unwrap();
    let results = store.search(&[0.0, 1.0, 0.0, 0.0], 5).unwrap();
    assert!(
        results.iter().any(|r| r.content.contains("fn b()")),
        "index lost after delete+insert: {results:?}"
    );
}

#[test]
fn stats_reports_the_built_index_not_the_handle_flag() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("db");

    {
        let mut store = VectorStore::new(&db_path, 4).unwrap();
        store
            .insert_chunks_with_ids(vec![chunk("fn a() {}", "a.rs", vec![1.0, 0.0, 0.0, 0.0])])
            .unwrap();
        store.build_index().unwrap();
    }

    // A freshly opened writer describes the database, not its own history.
    let store = VectorStore::new(&db_path, 4).unwrap();
    let stats = store.stats().unwrap();
    assert!(stats.indexed, "a built index must report indexed=true");
}

#[test]
fn read_only_open_uses_the_index_dimensions_without_db_metadata() {
    // `sync` rebuilds the index and never writes `db_metadata`, so a
    // read-only open must read dimensions from the index it is about to query.
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("db");

    {
        let mut store = VectorStore::new(&db_path, 4).unwrap();
        store
            .insert_chunks_with_ids(vec![chunk("fn a() {}", "a.rs", vec![1.0, 0.0, 0.0, 0.0])])
            .unwrap();
        store.build_index().unwrap();
    }

    let store = VectorStore::open_readonly(&db_path).unwrap();
    assert_eq!(store.dimensions(), 4);
    assert!(store.search(&[1.0, 0.0, 0.0, 0.0], 5).unwrap()[0]
        .content
        .contains("fn a()"));

    // The stored record, when present, must not override the index.
    {
        let mut store = VectorStore::new(&db_path, 4).unwrap();
        store.save_db_metadata("test-model", 4, true).unwrap();
    }
    let store = VectorStore::open_readonly(&db_path).unwrap();
    assert_eq!(store.dimensions(), 4);
}
