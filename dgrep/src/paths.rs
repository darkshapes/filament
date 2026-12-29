//! Single source of truth for filament's on-disk layout.
//!
//! Roots, in precedence order:
//!
//! | Concern              | Override               | Default                    |
//! |----------------------|------------------------|----------------------------|
//! | State root           | `$FILAMENT_HOME`       | `~/.config/fila`           |
//! | Global stores        | `<state root>/stores`  | (same)                     |
//! | Project mapping      | `<state root>/projects.json` | (same)              |
//! | Model cache          | `$FILAMENT_MODEL_CACHE`| `~/.cache/huggingface/hub`     |
//! | Local index DB       | n/a                    | `<repo>/.fila.db`          |
//!
//! The global store name is the first 16 hex chars of
//! `fila_hash::path_id("fila:store:v1:", repo)` — a BLAKE3 digest of the
//! canonical repo path, stable across Rust versions. fila-cli relies on this
//! being byte-identical, so it lives here and nowhere else.

use std::path::{Path, PathBuf};

pub const LOCAL_DB_NAME: &str = ".fila.db";
pub const PROJECTS_FILE: &str = "projects.json";

/// Domain tag for global store directory names.
pub const STORE_HASH_DOMAIN: &str = "fila:store:v1:";

/// Length of the hex store directory name (first 16 chars of the 64-char
/// digest, keeping directory names compact).
pub const STORE_HASH_LEN: usize = 16;

/// Resolved on-disk layout. Built once by the caller and passed down.
///
/// [`Paths::from_env`] resolves [`Self::state_root`] and [`Self::model_cache`]
/// from `$FILAMENT_HOME` / `$FILAMENT_MODEL_CACHE` / `dirs::home_dir()`;
/// [`Paths::new`] takes explicit roots and is what tests use.
#[derive(Debug, Clone)]
pub struct Paths {
    state_root: PathBuf,
    model_cache: PathBuf,
}

impl Paths {
    /// Reads `$FILAMENT_HOME` / `$FILAMENT_MODEL_CACHE` / `dirs::home_dir()`.
    /// The only place env and `dirs` are touched.
    pub fn from_env() -> Self {
        let state_root = std::env::var_os("FILAMENT_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| Self::default_state_root(&home_dir()));
        let model_cache = std::env::var_os("FILAMENT_MODEL_CACHE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| Self::default_model_cache(&home_dir()));
        Self {
            state_root,
            model_cache,
        }
    }

    /// Explicit roots, no env, no `dirs`. What tests use.
    pub fn new(state_root: PathBuf, model_cache: PathBuf) -> Self {
        Self {
            state_root,
            model_cache,
        }
    }

    /// The default state root (`~/.config/fila`) for a home directory.
    pub fn default_state_root(home: &Path) -> PathBuf {
        home.join(".config").join("fila")
    }

    /// The default model cache root (`~/.cache/huggingface/hub`) for a home
    /// directory, mirroring the huggingface-hub layout.
    pub fn default_model_cache(home: &Path) -> PathBuf {
        home.join(".cache").join("huggingface").join("hub")
    }

    pub fn state_root(&self) -> &Path {
        &self.state_root
    }

    pub fn model_cache(&self) -> &Path {
        &self.model_cache
    }

    /// Root directory holding global index stores (`<state_root>/stores`).
    pub fn global_stores_root(&self) -> PathBuf {
        self.state_root.join("stores")
    }

    /// `<state_root>/projects.json`
    pub fn mapping_file(&self) -> PathBuf {
        self.state_root.join(PROJECTS_FILE)
    }

    /// Global index DB for a repo: `<global_stores_root>/<hash(canonical repo)>`.
    pub fn global_db_path(&self, repo: &Path) -> PathBuf {
        let id = &fila_hash::path_id(STORE_HASH_DOMAIN, repo)[..STORE_HASH_LEN];
        self.global_stores_root().join(id)
    }
}

/// Local (per-repo) index DB: `<repo>/.fila.db`. `repo` is canonicalized when
/// possible; a non-canonical or non-existent path is used as given.
pub fn local_db_path(repo: &Path) -> PathBuf {
    canonical(repo).join(LOCAL_DB_NAME)
}

/// True if `p` is a global store, i.e. its parent is `<state_root>/stores`.
pub fn is_global_db_path(paths: &Paths, p: &Path) -> bool {
    p.parent()
        .is_some_and(|parent| parent == paths.global_stores_root())
}

/// True if `p` is a local per-repo index DB (filename `.fila.db`).
pub fn is_local_db_path(p: &Path) -> bool {
    p.file_name().is_some_and(|name| name == LOCAL_DB_NAME)
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn home_dir() -> PathBuf {
    dirs::home_dir().expect("Could not find home directory")
}

#[cfg(test)]
#[path = "../tests/internal/paths_tests.rs"]
mod tests;
