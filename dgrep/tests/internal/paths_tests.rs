// SPDX-License-Identifier: blessing

//! Internal tests for the `paths` module.
//!
//! Included from `paths.rs` via `#[path]` (paths is a file module, so the test
//! file sits beside it as `src/paths_tests.rs`), keeping access to the private
//! `home_dir` helper.

use std::path::Path;

use serial_test::serial;

use crate::paths::{
    home_dir, is_global_db_path, is_local_db_path, local_db_path, Paths, STORE_HASH_DOMAIN,
    STORE_HASH_LEN,
};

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

    assert!(!is_local_db_path(Path::new("/repo/.dgrep.db")));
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
