// SPDX-License-Identifier: blessing
//! Storage-layout contract: fila-cli and dgrep must agree on every on-disk
//! location (Stage 6 of the filament-storage-layout plan). Path-level only —
//! no DB, no model, no network.

mod hermetic;

use std::path::Path;

/// Injected `Paths`: global store + mapping live under the state root, local
/// DB in the repo.
#[test]
fn global_and_local_locations_follow_injected_paths() {
    let iso = hermetic::isolate();
    let paths = iso.paths();

    let repo = tempfile::tempdir().unwrap();
    let repo = repo.path().canonicalize().unwrap();

    let local = dgrep::paths::local_db_path(&repo);
    assert_eq!(local, repo.join(".fila.db"));
    assert!(dgrep::paths::is_local_db_path(&local));

    let global = paths.global_db_path(&repo);
    assert_eq!(global.parent().unwrap(), paths.global_stores_root());
    assert!(dgrep::paths::is_global_db_path(paths, &global));

    assert_eq!(
        paths.mapping_file(),
        paths.state_root().join("projects.json")
    );
}

/// The store a repo maps to is stable and classified as global; distinct repos
/// get distinct stores (the hash is injective for practical purposes).
#[test]
fn global_store_path_is_stable_and_unique_per_repo() {
    let _iso = hermetic::isolate();

    let repo_a = tempfile::tempdir().unwrap();
    let repo_b = tempfile::tempdir().unwrap();
    let a = repo_a.path().canonicalize().unwrap();
    let b = repo_b.path().canonicalize().unwrap();

    let paths = _iso.paths();

    let ga = paths.global_db_path(&a);
    assert_eq!(ga, paths.global_db_path(&a), "path must be stable");
    assert_ne!(
        ga,
        paths.global_db_path(&b),
        "distinct repos need distinct stores"
    );
}

/// Search discovers the store under the injected state root and only that one.
#[test]
fn search_discovers_store_under_configured_root() {
    let iso = hermetic::isolate();
    let paths = iso.paths();

    let repo = tempfile::tempdir().unwrap();
    let repo = repo.path().canonicalize().unwrap();

    // Nothing indexed anywhere yet.
    let found = dgrep::index::get_search_db_paths(paths, Some(repo.clone())).unwrap();
    assert!(found.is_empty(), "expected no databases, got {found:?}");

    // Create a store under the injected root; search must find exactly that one.
    let global = paths.global_db_path(&repo);
    std::fs::create_dir_all(&global).unwrap();
    let found = dgrep::index::get_search_db_paths(paths, Some(repo.clone())).unwrap();
    assert_eq!(found, vec![global], "new-root store must be discovered");
}

/// The deprecated `~/.dgrep` tree is never created or read; the hermetic
/// guard's Drop already asserts the real one is untouched, this pins the fake.
#[test]
fn no_legacy_state_dir_is_created() {
    let iso = hermetic::isolate();
    let paths = iso.paths();
    let repo = tempfile::tempdir().unwrap();
    let repo = repo.path().canonicalize().unwrap();

    let global = paths.global_db_path(&repo);
    std::fs::create_dir_all(&global).unwrap();
    let _ = dgrep::index::get_search_db_paths(paths, Some(repo)).unwrap();

    let legacy = Path::new(hermetic::Hermetic::fake_home()).join(".dgrep");
    assert!(
        !legacy.exists(),
        "legacy state dir {} must not be created",
        legacy.display()
    );
}
