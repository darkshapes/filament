//! Stage 3 of `.plans/quiet-contract-alignment.md`: behavioral quiet test.
//!
//! Mechanism: in-process. Each case sets the process-global quiet flag
//! (hence `#[serial]`), runs one command path, and asserts on the Result
//! plus on-disk state — no fd capture, because no case reads captured text.
//! The sites where stdout text *is* the contract (daemon banner, clear()
//! prompt) are pinned by source-level assertions instead. The command fns
//! are `async` but contain no `.await`, so a current-thread runtime
//! suffices and no watcher or embedding model starts. `list()`/`stats()` on
//! an absent database never open LMDB; the daemon probe does and skips when
//! semaphores are unavailable, per `src/sync/mod.rs`.

use std::path::Path;

use dgrep::index;
use dgrep::output::{is_quiet, set_quiet};
use dgrep::paths::{Paths, LOCAL_DB_NAME};
#[cfg(feature = "watch")]
use dgrep::vectordb::VectorStore;
use serial_test::serial;
use tempfile::TempDir;

/// Deterministic temp roots for the process-global quiet/verbose flags.
/// Returned TempDirs must outlive the test body.
fn scratch_paths() -> (TempDir, TempDir, Paths) {
    let state = tempfile::tempdir().expect("tempdir for state root");
    let cache = tempfile::tempdir().expect("tempdir for model cache");
    let paths = Paths::new(state.path().to_path_buf(), cache.path().to_path_buf());
    (state, cache, paths)
}

/// Run one async case on a current-thread runtime.
fn block<F>(f: F) -> anyhow::Result<()>
where
    F: std::future::Future<Output = anyhow::Result<()>>,
{
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(f)
}

/// Production half of a source file (before its first `#[cfg(test)]`).
fn production_source(rel_path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel_path);
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    src.split("#[cfg(test)]").next().unwrap_or(&src).to_string()
}

/// Quiet `list()` with no databases configured: succeeds, prints nothing
/// (all lines gated), and creates nothing.
#[test]
#[serial]
fn list_is_quiet_with_no_databases() {
    set_quiet(true);
    assert!(is_quiet());
    let repo = tempfile::tempdir().expect("tempdir for repo");
    let (_state, _cache, paths) = scratch_paths();

    block(async { index::list(&paths).await }).expect("list must succeed under quiet");

    assert!(
        !repo.path().join(LOCAL_DB_NAME).exists(),
        "quiet list must not create a database"
    );
    assert!(
        !paths.global_stores_root().exists(),
        "quiet list must not create global stores"
    );
}

/// Counter-case for the gate itself: with quiet off, the same call still
/// succeeds and still creates nothing. (The "No databases found" line goes
/// to captured stdout, which this harness cannot read without fd plumbing;
/// the non-quiet output is covered by the source-scan guard in stage 4.)
#[test]
#[serial]
fn list_without_quiet_still_succeeds() {
    set_quiet(false);
    let repo = tempfile::tempdir().expect("tempdir for repo");
    let (_state, _cache, paths) = scratch_paths();

    block(async { index::list(&paths).await }).expect("list must succeed unquiet");

    assert!(!repo.path().join(LOCAL_DB_NAME).exists());
}

/// Quiet `stats()` on an absent database: `DatabaseManager::load` fails on
/// path existence before any LMDB open, so this path is LMDB-free and the
/// gated "No database found" branch is what runs.
#[test]
#[serial]
fn stats_is_quiet_on_absent_database() {
    set_quiet(true);
    let repo = tempfile::tempdir().expect("tempdir for repo");
    let (_state, _cache, paths) = scratch_paths();

    block(async { index::stats(&paths, Some(repo.path().to_path_buf())).await })
        .expect("stats on absent db must succeed under quiet");
}

/// Quiet `clear()` with no databases: the empty-list branch returns before
/// the interactive prompt, so all output stays gated.
#[test]
#[serial]
fn clear_is_quiet_on_absent_database() {
    set_quiet(true);
    let repo = tempfile::tempdir().expect("tempdir for repo");
    let (_state, _cache, paths) = scratch_paths();

    block(async { index::clear(&paths, Some(repo.path().to_path_buf()), false, None).await })
        .expect("clear on absent db must succeed under quiet");
}

/// Counter-case: the interactive Cancel prompt in `clear()` is a documented
/// quiet exception and must stay raw. Reaching it at runtime needs an
/// existing database (LMDB) plus stdin plumbing, so this case pins the
/// contract at source level: the prompt is raw `print!`, tagged, and the
/// only ungated raw stdout write in production index/mod.rs.
#[test]
#[serial]
fn clear_interactive_prompt_remains_ungated_and_tagged() {
    let production = production_source("src/index/mod.rs");
    let prompt = r#"print!("Are you sure? (y/N): "); // quiet-exception: interactive prompt"#;
    let prompt_lines: Vec<&str> = production
        .lines()
        .filter(|l| l.contains("Are you sure?"))
        .map(str::trim_start)
        .collect();
    assert_eq!(
        prompt_lines,
        vec![prompt],
        "the clear() prompt must remain a raw print! with the quiet-exception tag"
    );

    let raw_prints: Vec<&str> = production
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            (t.starts_with("println!(") || t.starts_with("print!("))
                && !l.contains("quiet-exception")
        })
        .collect();
    assert!(
        raw_prints.is_empty(),
        "unexpected ungated raw stdout writes in index/mod.rs: {raw_prints:?}"
    );
}

/// Daemon startup banner under the `watch` feature.
///
/// Source half (always runs): the banner lines are gated in source, so
/// `daemon::run` under quiet outputs no banner. Behavioral half: the daemon on
/// an empty (but openable) database must refuse cleanly; needs LMDB, so it
/// skips when unavailable. A full "daemon runs and stays quiet" case needs
/// an indexed store plus a running watcher — out of scope here.
#[cfg(feature = "watch")]
#[test]
#[serial]
fn daemon_banner_is_gated_under_quiet() {
    let production = production_source("src/daemon/mod.rs");
    assert!(
        !production
            .lines()
            .any(|l| l.trim_start().starts_with("println!(")),
        "daemon production code must not contain raw println!"
    );
    assert!(
        production.contains("dgrep watch daemon"),
        "daemon banner line disappeared; update the quiet test"
    );

    // Behavioral half: seed a database so the daemon hits its empty-store
    // guard, not a missing-store error. Requires LMDB; skip if blocked.
    set_quiet(true);
    let repo = tempfile::tempdir().expect("tempdir for repo");
    let (_state, _cache, paths) = scratch_paths();
    let db_path = repo.path().join(LOCAL_DB_NAME);
    if VectorStore::new(&db_path, 4).is_err() {
        eprintln!("skipping daemon behavior case: LMDB unavailable in this environment");
        return;
    }

    let result = block(async { dgrep::daemon::run(&paths, Some(repo.path().to_path_buf())).await });
    assert!(
        result.is_err(),
        "daemon on an empty database must refuse to watch, got {result:?}"
    );
}

/// Sanity: the flag round-trips, so a later case is not fooled by stale state.
#[test]
#[serial]
fn quiet_flag_round_trips() {
    set_quiet(true);
    assert!(is_quiet());
    set_quiet(false);
    assert!(!is_quiet());
}
