#![allow(dead_code)] // shared module: not every test binary uses every accessor
//! Shared hermetic test setup (Stage 3.2): tests that touch dgrep state or the
//! embedding cache must run inside [`isolate`], which redirects every filesystem
//! location those calls can reach:
//!
//! - `FILAMENT_HOME` -> fresh temp dir (global store + projects mapping, for both
//!   fila-cli and dgrep — dgrep's `paths::*` honors it too)
//! - `FILAMENT_MODEL_CACHE` -> fresh temp dir (model weights; `model::effective_cache_dir`
//!   resolves through `demongrep::paths::model_cache_dir`, which honors it)
//! - `FASTEMBED_CACHE_DIR` -> fresh temp dir (fastembed weights; nothing lands in
//!   a repo-local `.fastembed_cache`)
//! - `HOME` -> a process-wide fake dir (dgrep's `get_search_db_paths` resolves its
//!   global-store lookup through `dirs::home_dir()`, which reads `$HOME`; dgrep
//!   stays untouched, so `$HOME` is the only lever)
//!
//! Note: dgrep's model cache root is `FILAMENT_MODEL_CACHE` / `~/.cache/huggingface`
//! (`HF_HOME` still wins over both — tests must not set it); `FASTEMBED_CACHE_DIR`
//! only feeds fastembed's own default, which filament no longer uses.
//!
//! Env vars are process-global while tests run as parallel threads, so every env
//! mutation is serialized under one mutex: each [`isolate`] guard holds it for its
//! lifetime. `HOME` is redirected exactly once per process and never restored (a
//! later test's temp dir would dangle for everyone); `FILAMENT_HOME` and
//! `FASTEMBED_CACHE_DIR` are re-pointed per test, since all users hold the lock.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::SystemTime;

use tempfile::TempDir;

/// Recursive snapshot: (path relative to root, mtime).
type Snapshot = Vec<(PathBuf, Option<SystemTime>)>;

static ENV_LOCK: Mutex<()> = Mutex::new(());
static FAKE_HOME: OnceLock<PathBuf> = OnceLock::new();
/// The real `~/.demongrep` path (if it existed) and its startup snapshot.
static BASELINE: OnceLock<Option<(PathBuf, Snapshot)>> = OnceLock::new();

/// A hermetic environment; holds the env mutex and a per-test temp root until dropped.
pub struct Hermetic {
    _lock: MutexGuard<'static, ()>,
    root: TempDir,
}

/// Serialize env mutations across tests (same lock [`isolate`] uses).
///
/// `config show` reads the process environment, so tests that set or clear
/// tracked vars must hold this guard for their whole lifetime.
pub fn env_lock() -> MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hermetic {
    /// The per-test `FILAMENT_HOME` (global stores + `projects.json` land here).
    pub fn filament_home(&self) -> PathBuf {
        self.root.path().join("filament-home")
    }

    /// The per-test `FASTEMBED_CACHE_DIR` (legacy fastembed default; filament reads
    /// `FILAMENT_MODEL_CACHE` instead — see [`Hermetic::model_cache_dir`]).
    pub fn cache_dir(&self) -> PathBuf {
        self.root.path().join("fastembed-cache")
    }

    /// The per-test `FILAMENT_MODEL_CACHE` (the model cache root filament reads).
    pub fn model_cache_dir(&self) -> PathBuf {
        self.root.path().join("model-cache")
    }

    /// The process-wide fake `$HOME` (shared by all tests in this binary).
    pub fn fake_home() -> &'static Path {
        FAKE_HOME.get_or_init(fake_home_dir)
    }
}

impl Drop for Hermetic {
    fn drop(&mut self) {
        // Skip while unwinding: a panic in Drop would abort instead of failing the test.
        if std::thread::panicking() {
            return;
        }
        assert_real_home_untouched();
    }
}

/// Set up the hermetic env; keep the returned guard alive for the whole test.
pub fn isolate() -> Hermetic {
    let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    // Baseline must be captured before any env mutation. The mutex guarantees this
    // is the first (and only) capture: no other thread mutates env concurrently.
    let real_home = std::env::var_os("HOME").map(PathBuf::from);
    let baseline = real_home
        .map(|home| home.join(".demongrep"))
        .and_then(|dir| snapshot_dir(&dir).map(|entries| (dir, entries)));
    let _ = BASELINE.set(baseline); // set at most once per process; later calls are no-ops

    std::env::set_var("HOME", Hermetic::fake_home());

    let root = TempDir::new().expect("hermetic tempdir");
    std::fs::create_dir_all(root.path().join("filament-home")).unwrap();
    std::fs::create_dir_all(root.path().join("fastembed-cache")).unwrap();
    std::env::set_var("FILAMENT_HOME", root.path().join("filament-home"));
    std::env::set_var("FASTEMBED_CACHE_DIR", root.path().join("fastembed-cache"));
    std::env::set_var("FILAMENT_MODEL_CACHE", root.path().join("model-cache"));

    Hermetic { _lock: lock, root }
}

/// The real `~/.demongrep` must be byte-stable across the whole test binary.
/// No baseline (the directory did not exist before the run) means there is nothing
/// to compare; a test *creating* it would instead fail the FILAMENT_HOME assertions.
fn assert_real_home_untouched() {
    let Some((dir, entries)) = BASELINE.get().and_then(|b| b.as_ref()) else {
        return;
    };
    let current = snapshot_dir(dir);
    assert_eq!(
        current.as_ref(),
        Some(entries),
        "real ~/.demongrep was modified by tests"
    );
}

/// Recursive (path, mtime) listing; `None` if the directory does not exist.
fn snapshot_dir(root: &Path) -> Option<Snapshot> {
    if !root.exists() {
        return None;
    }
    let mut entries = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let mtime = entry.metadata().ok().and_then(|m| m.modified().ok());
            if path.is_dir() {
                stack.push(path.clone());
            }
            entries.push((
                path.strip_prefix(root).unwrap_or(&path).to_path_buf(),
                mtime,
            ));
        }
    }
    entries.sort();
    Some(entries)
}

fn fake_home_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fila-hermetic-home-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create fake HOME");
    dir
}
