// SPDX-License-Identifier: blessing
#![allow(dead_code)] // shared module: not every test binary uses every accessor
//! Shared hermetic test setup. Tests that touch dgrep state or the embedding
//! cache run inside [`isolate`], which redirects every filesystem location via
//! an injected [`Paths`] — no env var is set for layout redirection:
//!
//! - state root -> `<temp>/filament-home` (global store + projects mapping)
//! - model cache -> `<temp>/model-cache` (model weights)
//! - `FASTEMBED_CACHE_DIR` -> `<temp>/fastembed-cache` (legacy fastembed default;
//!   filament reads the injected cache instead — see [`Hermetic::model_cache_dir`])
//! - `HOME` -> a process-wide fake dir (guards against a stray `from_env`
//!   regression: any real-home read lands in the fake dir and fails loudly)
//!
//! Note: `$HF_HOME` still wins over the injected model cache in
//! `fila_cli::model::effective_cache_dir`; tests must not set it.
//!
//! Env vars are process-global while tests run as parallel threads, so every
//! env mutation is serialized under one mutex: each [`isolate`] guard holds it
//! for its lifetime. `HOME` is redirected exactly once per process and never
//! restored (a later test's temp dir would dangle for everyone);
//! `FASTEMBED_CACHE_DIR` is re-pointed per test, since all users hold the lock.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::SystemTime;

use dgrep::paths::Paths;
use tempfile::TempDir;

/// Recursive snapshot: (path relative to root, mtime).
type Snapshot = Vec<(PathBuf, Option<SystemTime>)>;

static ENV_LOCK: Mutex<()> = Mutex::new(());
static FAKE_HOME: OnceLock<PathBuf> = OnceLock::new();
/// The real `~/.dgrep` path (if it existed) and its startup snapshot.
static BASELINE: OnceLock<Option<(PathBuf, Snapshot)>> = OnceLock::new();

/// A hermetic environment: an injected [`Paths`], an env-mutex guard, and a
/// per-test temp root until dropped.
pub struct Hermetic {
    _lock: MutexGuard<'static, ()>,
    root: TempDir,
    paths: Paths,
}

/// Serialize env mutations across tests (same lock [`isolate`] uses).
///
/// `config show` reads the process environment, so tests that set or clear
/// tracked vars must hold this guard for their whole lifetime.
pub fn env_lock() -> MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hermetic {
    /// The injected layout: no env, no `dirs` — everything resolves here.
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// The per-test `FILAMENT_HOME` (global stores + `projects.json` land here).
    pub fn filament_home(&self) -> PathBuf {
        self.root.path().join("filament-home")
    }

    /// The per-test `FASTEMBED_CACHE_DIR` (legacy fastembed default; filament reads
    /// the injected cache instead — see [`Hermetic::model_cache_dir`]).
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

/// Set up the hermetic environment; keep the returned guard alive for the
/// whole test. The layout is fully injected ([`Hermetic::paths`]); only
/// `HOME`/`FASTEMBED_CACHE_DIR` are set, to catch un-injected stray reads.
pub fn isolate() -> Hermetic {
    let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    // Baseline must be captured before any env mutation. The mutex guarantees this
    // is the first (and only) capture: no other thread mutates env concurrently.
    let real_home = std::env::var_os("HOME").map(PathBuf::from);
    let baseline = real_home
        .map(|home| home.join(".dgrep"))
        .and_then(|dir| snapshot_dir(&dir).map(|entries| (dir, entries)));
    let _ = BASELINE.set(baseline); // set at most once per process; later calls are no-ops

    std::env::set_var("HOME", Hermetic::fake_home());

    let root = TempDir::new().expect("hermetic tempdir");
    std::fs::create_dir_all(root.path().join("filament-home")).unwrap();
    std::fs::create_dir_all(root.path().join("fastembed-cache")).unwrap();
    std::env::set_var("FASTEMBED_CACHE_DIR", root.path().join("fastembed-cache"));

    let paths = Paths::new(
        root.path().join("filament-home"),
        root.path().join("model-cache"),
    );

    Hermetic {
        _lock: lock,
        root,
        paths,
    }
}

/// The real `~/.dgrep` must be byte-stable across the whole test binary.
/// No baseline (the directory did not exist before the run) means there is nothing
/// to compare; a test *creating* it would instead fail the state-root assertions.
fn assert_real_home_untouched() {
    let Some((dir, entries)) = BASELINE.get().and_then(|b| b.as_ref()) else {
        return;
    };
    let current = snapshot_dir(dir);
    assert_eq!(
        current.as_ref(),
        Some(entries),
        "real ~/.dgrep was modified by tests"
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
