// SPDX-License-Identifier: blessing

//! Internal tests for the `vectordb` module.
//!
//! Included from `vectordb/mod.rs` via `#[path]`, so tests reach `store.rs`'s
//! private `VectorStore::inner` handle (legacy-schema rewrite, stored-mtime
//! assertions). LMDB tests are the ones that need sysv semaphores.

use std::time::SystemTime;

use tempfile::tempdir;

use crate::chunker::{Chunk, ChunkKind};
use crate::embed::EmbeddedChunk;
use crate::vectordb::store::VectorStore;
use crate::vectordb::types::{self, get_mtime};
use crate::vectordb::{FileMeta, FileStat, ReindexDecision, SCHEMA_VERSION};

#[test]
fn test_vector_store_creation() {
    let temp_dir = tempdir().unwrap();
    let db_path = temp_dir.path().join("test.db");

    let store = VectorStore::new(&db_path, 384);
    assert!(store.is_ok());

    let store = store.unwrap();
    assert_eq!(store.dimensions(), 384);
    assert!(!store.is_indexed());
}

#[test]
fn test_insert_and_search() {
    let temp_dir = tempdir().unwrap();
    let db_path = temp_dir.path().join("test.db");

    let mut store = VectorStore::new(&db_path, 4).unwrap();

    // Create test chunks with different embeddings
    let chunks = vec![
        EmbeddedChunk::new(
            Chunk::new(
                "fn authenticate() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "auth.rs".to_string(),
            ),
            vec![1.0, 0.0, 0.0, 0.0], // Close to query
        ),
        EmbeddedChunk::new(
            Chunk::new(
                "fn calculate() {}".to_string(),
                2,
                3,
                ChunkKind::Function,
                "math.rs".to_string(),
            ),
            vec![0.0, 1.0, 0.0, 0.0], // Far from query
        ),
    ];

    // Insert
    let count = store.insert_chunks(chunks).unwrap();
    assert_eq!(count, 2);

    // Build index
    store.build_index().unwrap();
    assert!(store.is_indexed());

    // Search with query similar to first chunk
    let query = vec![0.9, 0.1, 0.0, 0.0];
    let results = store.search(&query, 2).unwrap();

    assert_eq!(results.len(), 2);
    // First result should be the authenticate function (closer to query)
    assert!(results[0].content.contains("authenticate"));
    assert!(results[0].score > results[1].score);
}

#[test]
fn test_stats() {
    let temp_dir = tempdir().unwrap();
    let db_path = temp_dir.path().join("test.db");

    let mut store = VectorStore::new(&db_path, 4).unwrap();

    let chunks = vec![
        EmbeddedChunk::new(
            Chunk::new(
                "fn test1() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "file1.rs".to_string(),
            ),
            vec![1.0, 0.0, 0.0, 0.0],
        ),
        EmbeddedChunk::new(
            Chunk::new(
                "fn test2() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "file2.rs".to_string(),
            ),
            vec![0.0, 1.0, 0.0, 0.0],
        ),
    ];

    store.insert_chunks(chunks).unwrap();
    store.build_index().unwrap();

    let stats = store.stats().unwrap();
    assert_eq!(stats.total_chunks, 2);
    assert_eq!(stats.total_files, 2);
    assert!(stats.indexed);
    assert_eq!(stats.dimensions, 4);
}

#[test]
fn test_clear() {
    let temp_dir = tempdir().unwrap();
    let db_path = temp_dir.path().join("test.db");

    let mut store = VectorStore::new(&db_path, 4).unwrap();

    let chunks = vec![EmbeddedChunk::new(
        Chunk::new(
            "fn test() {}".to_string(),
            0,
            1,
            ChunkKind::Function,
            "test.rs".to_string(),
        ),
        vec![1.0, 0.0, 0.0, 0.0],
    )];

    store.insert_chunks(chunks).unwrap();
    store.build_index().unwrap();

    let stats = store.stats().unwrap();
    assert_eq!(stats.total_chunks, 1);

    store.clear().unwrap();

    let stats = store.stats().unwrap();
    assert_eq!(stats.total_chunks, 0);
    assert!(!stats.indexed);
}

#[test]
fn test_get_chunk() {
    let temp_dir = tempdir().unwrap();
    let db_path = temp_dir.path().join("test.db");

    let mut store = VectorStore::new(&db_path, 4).unwrap();

    let chunks = vec![EmbeddedChunk::new(
        Chunk::new(
            "fn test() {}".to_string(),
            0,
            1,
            ChunkKind::Function,
            "test.rs".to_string(),
        ),
        vec![1.0, 0.0, 0.0, 0.0],
    )];

    store.insert_chunks(chunks).unwrap();

    let metadata = store.get_chunk(0).unwrap();
    assert!(metadata.is_some());

    let metadata = metadata.unwrap();
    assert_eq!(metadata.content, "fn test() {}");
    assert_eq!(metadata.path, "test.rs");
}

#[test]
fn test_persistence() {
    let temp_dir = tempdir().unwrap();
    let db_path = temp_dir.path().join("test.db");

    // First session: insert and close
    {
        let mut store = VectorStore::new(&db_path, 4).unwrap();

        let chunks = vec![EmbeddedChunk::new(
            Chunk::new(
                "fn test() {}".to_string(),
                0,
                1,
                ChunkKind::Function,
                "test.rs".to_string(),
            ),
            vec![1.0, 0.0, 0.0, 0.0],
        )];

        store.insert_chunks(chunks).unwrap();
        store.build_index().unwrap();
    }

    // Second session: reopen and verify
    {
        let store = VectorStore::new(&db_path, 4).unwrap();

        let stats = store.stats().unwrap();
        assert_eq!(stats.total_chunks, 1);

        let metadata = store.get_chunk(0).unwrap();
        assert!(metadata.is_some());
    }
}

// ========== reindex_decision (pure, no LMDB) ==========

fn meta(hash: &str, mtime: u64, size: u64, chunk_ids: Vec<u32>) -> FileMeta {
    FileMeta {
        hash: hash.to_string(),
        mtime,
        size,
        chunk_count: chunk_ids.len(),
        chunk_ids,
    }
}

#[test]
fn reindex_unchanged_when_mtime_and_size_match() {
    let stored = meta("h", 100, 42, vec![1, 2]);
    let cur = FileStat {
        mtime: 100,
        size: 42,
    };
    // Hash is irrelevant on the fast path; empty string proves it is unused.
    assert_eq!(
        types::reindex_decision(Some(&stored), cur, ""),
        ReindexDecision::Unchanged
    );
}

#[test]
fn reindex_touch_only_when_hash_matches() {
    let stored = meta("h", 100, 42, vec![1, 2]);
    let cur = FileStat {
        mtime: 200,
        size: 42,
    };
    let decision = types::reindex_decision(Some(&stored), cur, "h");
    assert!(decision.is_touch_only());
    assert!(!decision.needs_reindex());
    assert!(decision.old_chunk_ids().is_empty());
}

#[test]
fn reindex_changed_returns_old_chunk_ids() {
    let stored = meta("old", 100, 42, vec![7, 8, 9]);
    let cur = FileStat {
        mtime: 200,
        size: 50,
    };
    let decision = types::reindex_decision(Some(&stored), cur, "new");
    assert_eq!(
        decision,
        ReindexDecision::Changed {
            old_chunk_ids: vec![7, 8, 9]
        }
    );
    assert!(decision.needs_reindex());
}

#[test]
fn reindex_new_without_stored_meta() {
    let cur = FileStat {
        mtime: 100,
        size: 42,
    };
    let decision = types::reindex_decision(None, cur, "h");
    assert_eq!(decision, ReindexDecision::New);
    assert!(decision.needs_reindex());
    assert!(decision.old_chunk_ids().is_empty());
}

// ========== check_file_needs_reindex (LMDB) ==========

#[test]
fn check_touch_updates_stored_mtime() {
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };
    let file = dir.path().join("f.txt");
    std::fs::write(&file, "hello").unwrap();

    let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();

    // New file -> needs re-index, no old chunks
    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(needs);
    assert!(ids.is_empty());

    store.update_file_metadata(&file, vec![1, 2]).unwrap();

    // Unchanged -> fast path
    let (needs, _) = store.check_file_needs_reindex(&file).unwrap();
    assert!(!needs);

    // Touch: mtime changes, content does not
    let future = SystemTime::now() + std::time::Duration::from_secs(10);
    set_mtime(&file, future);

    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(!needs, "touched file must not require re-index");
    assert!(ids.is_empty());

    // The stored mtime was refreshed, so the next check takes the
    // mtime+size fast path instead of re-reading the file.
    assert_stored_mtime_matches_disk(&store, &file);

    let tracked = store.tracked_files().unwrap();
    assert_eq!(tracked.len(), 1);

    let (files, chunks, size) = store.file_metadata_stats().unwrap();
    assert_eq!((files, chunks), (1, 2));
    assert_eq!(size, 5);
}

#[test]
fn check_touch_then_check_again_takes_fast_path() {
    // Stage 5 regression: the pre-fix check saw a touch, confirmed the
    // hash, but never refreshed the stored mtime, so every later check
    // paid a full BLAKE3 read. The stored mtime must match the disk
    // mtime after the touch check — that equality is exactly the fast
    // path's condition, so the follow-up check cannot hash.
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };
    let file = dir.path().join("f.txt");
    std::fs::write(&file, "payload").unwrap();

    let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();
    store.check_file_needs_reindex(&file).unwrap();
    store.update_file_metadata(&file, vec![1]).unwrap();

    set_mtime(
        &file,
        SystemTime::now() + std::time::Duration::from_secs(10),
    );
    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(!needs);
    assert!(ids.is_empty());

    // Fast-path condition holds: stored mtime == on-disk mtime.
    assert_stored_mtime_matches_disk(&store, &file);

    // Second check after the refresh: unchanged, still no old chunks.
    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(!needs);
    assert!(ids.is_empty());
}

#[test]
fn check_changed_content_returns_old_chunk_ids() {
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };
    let file = dir.path().join("f.txt");
    std::fs::write(&file, "v1").unwrap();

    let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();
    store.check_file_needs_reindex(&file).unwrap();
    store.update_file_metadata(&file, vec![4, 5]).unwrap();

    // Same size, different content: bump mtime to force the slow path
    std::fs::write(&file, "v2").unwrap();
    set_mtime(
        &file,
        SystemTime::now() + std::time::Duration::from_secs(10),
    );

    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(needs);
    assert_eq!(ids, vec![4, 5]);
}

#[test]
fn reindex_records_new_chunk_ids_after_update() {
    // Stage 5 regression (stale-ID scenario): after a re-index records
    // new chunk IDs, the next check must return exactly those IDs —
    // never IDs left over from an earlier generation of the file.
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };
    let file = dir.path().join("f.txt");
    std::fs::write(&file, "v1").unwrap();

    let mut store = VectorStore::new(&dir.path().join("db"), 4).unwrap();
    store.update_file_metadata(&file, vec![1, 2, 3]).unwrap();

    // First re-index: content changed, old generation (1,2,3) is reported.
    std::fs::write(&file, "v2").unwrap();
    set_mtime(
        &file,
        SystemTime::now() + std::time::Duration::from_secs(10),
    );
    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(needs);
    assert_eq!(ids, vec![1, 2, 3]);

    // Re-index completes: new generation (4,5) is recorded.
    store.update_file_metadata(&file, vec![4, 5]).unwrap();

    // Second change: only the new IDs may come back; the old generation
    // must be gone. mtime is stored with whole-second granularity, so
    // the bump must clear the second stored above (which was itself a
    // future timestamp), and the size must change too — equal size plus
    // a colliding mtime second is exactly the fast path's "unchanged"
    // condition.
    std::fs::write(&file, "v3-longer").unwrap();
    set_mtime(
        &file,
        SystemTime::now() + std::time::Duration::from_secs(10) + std::time::Duration::from_secs(5),
    );
    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(needs);
    assert_eq!(ids, vec![4, 5]);

    // Once indexed, the file is unchanged and yields no IDs.
    store.update_file_metadata(&file, vec![6]).unwrap();
    let (needs, ids) = store.check_file_needs_reindex(&file).unwrap();
    assert!(!needs);
    assert!(ids.is_empty());
}

#[test]
fn legacy_db_metadata_version_is_reported_for_reset() {
    // A store written under an old schema keeps its version on disk and
    // `get_db_metadata` reports it verbatim, so the index entry point's
    // `version < SCHEMA_VERSION` check fires. (Per the error+guidance
    // policy that check now errors with remediation guidance instead of
    // wiping; see `index::schema_mismatch_error`.)
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };
    let db_path = dir.path().join("db");

    let mut store = VectorStore::new(&db_path, 4).unwrap();
    store.save_db_metadata("model-a", 4, true).unwrap();

    // Simulate a pre-fila-hash database: rewrite the record with an old
    // schema version.
    let mut wtxn = store.inner.env.write_txn().unwrap();
    let mut legacy = store
        .inner
        .db_metadata
        .get(&wtxn, "metadata")
        .unwrap()
        .expect("metadata just written");
    legacy.version = 1;
    store
        .inner
        .db_metadata
        .put(&mut wtxn, "metadata", &legacy)
        .unwrap();
    wtxn.commit().unwrap();
    drop(store);

    let reopened = VectorStore::new(&db_path, 4).unwrap();
    let stored = reopened.get_db_metadata().unwrap().unwrap();
    assert_eq!(stored.version, 1);
    assert!(
        stored.version < SCHEMA_VERSION,
        "legacy store must trip the reset check"
    );
}

#[test]
fn legacy_file_meta_json_is_removed_on_open() {
    // Stage 4's one-time cleanup: an upgraded database directory still
    // carrying the JSON metadata file must not keep it after the store
    // is opened.
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };
    let db_path = dir.path().join("db");
    std::fs::create_dir_all(&db_path).unwrap();
    let legacy = db_path.join("file_meta.json");
    std::fs::write(&legacy, "{}").unwrap();

    let _store = VectorStore::new(&db_path, 4).unwrap();
    assert!(
        !legacy.exists(),
        "stale file_meta.json must be removed on open"
    );
}

#[test]
fn compute_hash_matches_fila_hash() {
    // Ported from the deleted cache/file_meta.rs: the store's hash must
    // be exactly the `fila:file:v1:` fila-hash fingerprint.
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };
    let file = dir.path().join("f.txt");
    std::fs::write(&file, "hello fila-hash").unwrap();

    assert_eq!(
        types::compute_hash(&file).unwrap(),
        fila_hash::hash_file("fila:file:v1:", &file).unwrap()
    );
}

#[test]
fn db_metadata_reports_stored_model_faithfully() {
    let dir = tempdir();
    let Ok(dir) = dir else {
        eprintln!("skipping: tempdir unavailable");
        return;
    };

    {
        let mut store = VectorStore::new(&dir.path().join("db"), 384).unwrap();
        store.save_db_metadata("model-a", 384, true).unwrap();
    }

    // Reopen: the stored model must be reported verbatim, not synthesized
    // from whatever the caller asks about.
    let store = VectorStore::new(&dir.path().join("db"), 384).unwrap();
    let stored = store.get_db_metadata().unwrap();
    let Some(stored) = stored else {
        panic!("stored DbMetadata must survive a reopen");
    };
    assert_eq!(stored.model_name, "model-a");
    assert_eq!(stored.dimensions, 384);
    assert!(stored.last_full_index.is_some());

    // Mismatch detection must actually fire.
    assert!(stored.is_current("model-a", 384));
    assert!(!stored.is_current("model-b", 384));
    assert!(!stored.is_current("model-a", 768));
}

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[cfg(unix)]
extern "C" {
    fn utimensat(
        dirfd: i32,
        path: *const std::ffi::c_char,
        times: *const Timespec,
        flags: i32,
    ) -> i32;
}

/// Set a file's mtime explicitly (tests need to change mtime without
/// changing size, and without relying on clock granularity).
#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "libc interop: utimensat with AT_FDCWD and a NUL-terminated path"
)]
fn set_mtime(path: &std::path::Path, mtime: SystemTime) {
    const AT_FDCWD: i32 = if cfg!(target_os = "macos") { -2 } else { -100 };
    let secs = mtime.duration_since(SystemTime::UNIX_EPOCH).unwrap();
    let times = [
        Timespec {
            tv_sec: secs.as_secs() as i64,
            tv_nsec: 0,
        },
        Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        },
    ];
    let c_path = std::ffi::CString::new(path.to_string_lossy().as_ref()).unwrap();
    let rc = unsafe { utimensat(AT_FDCWD, c_path.as_ptr(), times.as_ptr(), 0) };
    assert_eq!(rc, 0, "utimensat failed");
}

/// Assert the stored mtime equals the file's current mtime, proving a
/// previous check refreshed it (the fast-path condition).
fn assert_stored_mtime_matches_disk(store: &VectorStore, file: &std::path::Path) {
    let rtxn = store.inner.env.read_txn().unwrap();
    let key = file.to_string_lossy().to_string();
    let stored = store.inner.file_metadata.get(&rtxn, &key).unwrap();
    let Some(stored) = stored else {
        panic!("no stored metadata for {:?}", file);
    };
    let disk = get_mtime(file).unwrap();
    assert_eq!(
        stored.mtime, disk,
        "stored mtime must be refreshed after a touch-only change"
    );
    assert_eq!(stored.size, std::fs::metadata(file).unwrap().len());
}

/// Regression guard: production code in store.rs must use `info_print!`, never raw
/// `println!` (which leaks into `--format json` stdout).
#[test]
fn test_no_raw_println_in_production_code() {
    let src = std::fs::read_to_string("src/vectordb/store.rs");
    let Ok(src) = src else {
        eprintln!("skipping: cannot read src/vectordb/store.rs");
        return;
    };
    let prod = src
        .find("#[cfg(test)]")
        .map(|i| &src[..i])
        .unwrap_or(src.as_str());
    for (n, line) in prod.lines().enumerate() {
        let raw = line.replace("eprintln!", "").replace("info_print!", "");
        assert!(
            !raw.contains("println!"),
            "raw println! at line {}: {} (use info_print!)",
            n + 1,
            line.trim()
        );
    }
}
