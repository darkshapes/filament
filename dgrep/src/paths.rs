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
mod tests {
    use super::*;
    use serial_test::serial;

    #[test]
    fn paths_derive_from_state_root() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().to_path_buf(), tmp.path().join("models"));

        assert_eq!(paths.state_root(), tmp.path());
        assert_eq!(paths.global_stores_root(), tmp.path().join("stores"));
        assert_eq!(paths.mapping_file(), tmp.path().join("projects.json"));
    }

    /// The only test that touches the process env: `#[serial]` keeps it away
    /// from every other test in this binary, so no mutex is needed.
    #[test]
    #[serial]
    fn from_env_overrides_and_fallbacks() {
        // Override wins for both roots.
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("models");
        unsafe {
            std::env::set_var("FILAMENT_HOME", tmp.path());
            std::env::set_var("FILAMENT_MODEL_CACHE", &cache);
        }
        let paths = Paths::from_env();
        assert_eq!(paths.state_root(), tmp.path());
        assert_eq!(paths.model_cache(), cache);

        // Empty overrides fall back to the home defaults; the assertion
        // compares shapes only and never touches the real home directory.
        unsafe {
            std::env::set_var("FILAMENT_HOME", "");
            std::env::set_var("FILAMENT_MODEL_CACHE", "");
        }
        let paths = Paths::from_env();
        assert_eq!(paths.state_root(), Paths::default_state_root(&home_dir()));
        assert_eq!(paths.model_cache(), Paths::default_model_cache(&home_dir()));

        unsafe {
            std::env::remove_var("FILAMENT_HOME");
            std::env::remove_var("FILAMENT_MODEL_CACHE");
        }
    }

    #[test]
    fn local_db_path_is_fila_db_under_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().canonicalize().unwrap(); // macOS: /tmp -> /private/tmp
        let path = local_db_path(tmp.path());
        assert_eq!(path, repo.join(".fila.db"));
        assert!(is_local_db_path(&path));
        let paths = Paths::new(tmp.path().to_path_buf(), tmp.path().join("models"));
        assert!(!is_global_db_path(&paths, &path));
    }

    #[test]
    fn global_db_path_uses_fila_hash_store_scheme() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().canonicalize().unwrap();
        // Known vector for the store domain (verified against blake3 1.8.7);
        // the directory name is the first 16 hex chars.
        assert_eq!(
            &fila_hash::hash_bytes(STORE_HASH_DOMAIN, b"/repos/demo")[..STORE_HASH_LEN],
            "44f0542efcc69ad3"
        );

        let paths = Paths::new(tmp.path().to_path_buf(), tmp.path().join("models"));
        let expected = tmp
            .path()
            .join("stores")
            .join(&fila_hash::path_id(STORE_HASH_DOMAIN, &repo)[..STORE_HASH_LEN]);

        assert_eq!(paths.global_db_path(&repo), expected);
    }

    #[test]
    fn classification_by_parent_and_filename() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().to_path_buf(), tmp.path().join("models"));

        let global = paths.global_db_path(tmp.path());
        assert!(is_global_db_path(&paths, &global));
        assert!(!is_local_db_path(&global));

        // A file that merely lives under a directory named "stores" is not global.
        let impostor = tmp.path().join("elsewhere").join("stores").join("abc123");
        assert!(!is_global_db_path(&paths, &impostor));

        assert!(!is_local_db_path(Path::new("/repo/.demongrep.db")));
    }

    #[test]
    fn global_index_search_clear_round_trip_under_injected_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().to_path_buf(), tmp.path().join("models"));

        let repo = tempfile::tempdir().unwrap();
        let repo = repo.path().canonicalize().unwrap();

        // Simulate `index --global` side effects (get_index_db_path's contract).
        let db = paths.global_db_path(&repo);
        std::fs::create_dir_all(paths.global_stores_root()).unwrap();
        std::fs::create_dir_all(&db).unwrap();
        std::fs::write(
            paths.mapping_file(),
            serde_json::to_string_pretty(&std::collections::HashMap::from([(
                repo.to_string_lossy().to_string(),
                db.to_string_lossy().to_string(),
            )]))
            .unwrap(),
        )
        .unwrap();

        // Search must find the global store and classify it as global.
        let found = crate::index::get_search_db_paths(&paths, Some(repo.clone())).unwrap();
        assert_eq!(found, vec![db.clone()], "global store must be discoverable");
        assert!(is_global_db_path(&paths, &found[0]));

        // Everything lives under the injected root...
        assert!(paths.global_stores_root().starts_with(tmp.path()));
        assert!(paths.mapping_file().starts_with(tmp.path()));
    }
}
