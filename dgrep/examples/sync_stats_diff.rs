//! Stage 4 verification harness: the watch daemon must leave the vector
//! store in the state the edit implies, without any CLI-side sync to compare
//! against. `sync::sync` is hash-based and idempotent, so the expectation is
//! derived from the scratch project contents, not a second run.
//!
//! Run unsandboxed: LMDB write transactions need real file locks.
//!
//!   cargo run -p dgrep --features watch --example sync_stats_diff

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use dgrep::index;
use dgrep::paths::Paths;
use dgrep::vectordb::VectorStore;

/// Assert the store reflects "only alpha.rs remains, fully indexed".
fn assert_expected_state(db_path: &Path) -> Result<()> {
    // A read-only open fails when the arroy index is missing or unbuilt.
    let store = VectorStore::open_readonly(db_path)?;
    let stats = store.stats()?;
    anyhow::ensure!(
        stats.total_files == 1,
        "expected 1 file, got {}",
        stats.total_files
    );
    anyhow::ensure!(stats.indexed, "store reports itself unindexed");
    anyhow::ensure!(
        stats.dimensions == 384,
        "unexpected dims {}",
        stats.dimensions
    );
    let tracked = store.tracked_files()?;
    anyhow::ensure!(
        tracked.len() == 1,
        "expected 1 tracked file, got {tracked:?}"
    );
    anyhow::ensure!(
        tracked[0].ends_with("alpha.rs"),
        "tracked file should be alpha.rs, got {}",
        tracked[0]
    );
    println!(
        "OK: chunks={} files=1 indexed=true dims=384 tracked=alpha.rs",
        stats.total_chunks
    );
    Ok(())
}

fn paths_for(tmp: &Path) -> Paths {
    Paths::new(tmp.join("state"), tmp.join("models"))
}

fn main() -> Result<()> {
    // heed ties LMDB reader slots to threads (10 POSIX semaphores per process
    // max). A tokio runtime migrates tasks across threads, orphaning slots and
    // producing MDB_BAD_RSLOT. All LMDB work here is short and synchronous, so
    // a plain single-threaded runtime keeps every transaction on one thread.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(run())
}

async fn run() -> Result<()> {
    let tmp = std::env::temp_dir().join(format!("dgrep-stats-diff-{}", std::process::id()));
    std::fs::create_dir_all(&tmp)?;

    let root: std::path::PathBuf = tmp.join("project");
    std::fs::create_dir_all(&root)?;
    std::fs::write(root.join("alpha.rs"), "fn alpha() { println!(\"one\"); }\n")?;
    std::fs::write(root.join("beta.rs"), "fn beta() { println!(\"two\"); }\n")?;
    let db_path = root.join(".fila.db");

    // Full index via the `fila index` path.
    index::index(
        &paths_for(&tmp),
        Some(root.clone()),
        false,
        false,
        false,
        None,
        dgrep::chunker::DEFAULT_MAX_FILE_SIZE,
    )
    .await?;

    // Start the watch daemon and wait for its watcher to be active.
    let watching = Arc::new(AtomicBool::new(false));
    let signal = watching.clone();
    let daemon_root = root.clone();
    let daemon_paths = paths_for(&tmp);
    let daemon = tokio::spawn(async move {
        dgrep::daemon::run_with_signal(&daemon_paths, Some(daemon_root), signal).await
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    while !watching.load(Ordering::SeqCst) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    anyhow::ensure!(
        watching.load(Ordering::SeqCst),
        "daemon did not start watching"
    );
    // Let the debouncer settle so both edits land in one batch.
    tokio::time::sleep(Duration::from_millis(500)).await;

    // The edit: alpha changes, beta is deleted.
    std::fs::write(root.join("alpha.rs"), "fn alpha() { /* edited */ }\n")?;
    std::fs::remove_file(root.join("beta.rs"))?;

    // Poll until the store reflects the edit or we time out.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut last_err = None;
    loop {
        match assert_expected_state(&db_path) {
            Ok(()) => break,
            Err(e) => {
                if Instant::now() > deadline {
                    daemon.abort();
                    let _ = daemon.await;
                    anyhow::bail!("store never reached expected state: {e}");
                }
                last_err = Some(e);
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
    daemon.abort();
    let _ = daemon.await;
    if let Some(e) = last_err {
        println!("(settled after a transient state: {e})");
    }

    println!("MATCH: daemon applied the edit without any CLI-side sync");
    std::fs::remove_dir_all(&tmp)?;
    Ok(())
}
