// SPDX-License-Identifier: blessing

//! Internal tests for the `fts` module (`tantivy_store.rs`).
//!
//! Included from `fts/mod.rs` via `#[path]`.

use anyhow::Result;

use tempfile::tempdir;

use crate::fts::FtsStore;

#[test]
fn test_fts_basic() -> Result<()> {
    let dir = tempdir()?;
    let db_path = dir.path().to_path_buf();

    let mut store = FtsStore::new(&db_path)?;

    // Add some chunks
    store.add_chunk(
        1,
        "fn hello_world() { println!(\"Hello!\"); }",
        "src/main.rs",
        Some("hello_world"),
        "function",
        &["Hello!".to_string()],
    )?;
    store.add_chunk(
        2,
        "struct UserConfig { name: String, age: u32 }",
        "src/config.rs",
        Some("UserConfig"),
        "struct",
        &[],
    )?;
    store.add_chunk(
        3,
        "fn process_data(data: Vec<u8>) -> Result<()>",
        "src/processor.rs",
        Some("process_data"),
        "function",
        &[],
    )?;

    store.commit()?;

    // Search for hello
    let results = store.search("hello", 10)?;
    assert!(!results.is_empty());
    assert_eq!(results[0].chunk_id, 1);

    // Search for UserConfig
    let results = store.search("UserConfig", 10)?;
    assert!(!results.is_empty());
    assert_eq!(results[0].chunk_id, 2);

    // Search for process
    let results = store.search("process data", 10)?;
    assert!(!results.is_empty());
    assert_eq!(results[0].chunk_id, 3);

    Ok(())
}

#[test]
fn test_fts_delete() -> Result<()> {
    let dir = tempdir()?;
    let db_path = dir.path().to_path_buf();

    let mut store = FtsStore::new(&db_path)?;

    store.add_chunk(1, "test content one", "file1.rs", None, "block", &[])?;
    store.add_chunk(2, "test content two", "file2.rs", None, "block", &[])?;
    store.commit()?;

    // Should find both
    let results = store.search("test content", 10)?;
    assert_eq!(results.len(), 2);

    // Delete one
    store.delete_chunk(1)?;
    store.commit()?;

    // Should find only one
    let results = store.search("test content", 10)?;
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].chunk_id, 2);

    Ok(())
}

#[test]
fn test_fts_string_literals() -> Result<()> {
    let dir = tempdir()?;
    let db_path = dir.path().to_path_buf();

    let mut store = FtsStore::new(&db_path)?;

    // Add chunks with string literals
    store.add_chunk(
        1,
        "requestHeaders = [(\"API-VERSION\", \"2\")]",
        "src/api.rs",
        None,
        "block",
        &["API-VERSION".to_string(), "2".to_string()],
    )?;
    store.add_chunk(
        2,
        "const version = \"1.0\";",
        "src/version.rs",
        None,
        "block",
        &["1.0".to_string()],
    )?;
    store.commit()?;

    // Search for "api-version 2" should find the first chunk
    let results = store.search("api-version 2", 10)?;
    assert!(
        !results.is_empty(),
        "Should find chunk with API-VERSION and 2"
    );

    Ok(())
}
