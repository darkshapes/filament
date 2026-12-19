//! Stage 4 migration: a global store created under the pre-`fila-hash`
//! directory naming (found via the projects.json mapping) is renamed to the
//! current store path when indexing runs, instead of being orphaned.

use std::fs;
use std::path::Path;

use demongrep::index::get_search_db_paths;
use demongrep::paths;

use std::sync::Mutex;

/// `FILAMENT_HOME` is process-wide; serialize the tests that touch it.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn with_home<T>(body: impl FnOnce(&Path) -> T) -> T {
    let _lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    // SAFETY: the env lock above serializes all tests touching this var.
    unsafe { std::env::set_var("FILAMENT_HOME", tmp.path()) };
    let result = body(tmp.path());
    unsafe { std::env::remove_var("FILAMENT_HOME") };
    result
}

fn write_mapping(repo: &Path, db_path: &Path) {
    let mapping = std::collections::HashMap::from([(
        repo.to_string_lossy().to_string(),
        db_path.to_string_lossy().to_string(),
    )]);
    fs::create_dir_all(paths::mapping_file().parent().unwrap()).unwrap();
    fs::write(
        paths::mapping_file(),
        serde_json::to_string_pretty(&mapping).unwrap(),
    )
    .unwrap();
}

/// A legacy store recorded in projects.json is discoverable via its mapping
/// after being adopted at the current-scheme path.
#[test]
fn legacy_store_is_adopted_at_current_path() {
    with_home(|home| {
        let repo = tempfile::tempdir().unwrap();
        let repo = repo.path().canonicalize().unwrap();

        let current = paths::global_db_path(&repo);
        fs::create_dir_all(home.join("stores")).unwrap();

        // Simulate a store from an older Rust version's DefaultHasher output.
        let legacy = home.join("stores").join("deadbeefdeadbeef");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("marker.txt"), b"legacy store").unwrap();
        write_mapping(&repo, &legacy);

        // Adoption is triggered by the index flow; exercise the same contract
        // search relies on: the current path must exist once migration ran.
        demongrep::index::migrate_legacy_global_store_for_test(&repo);
        assert!(
            current.exists(),
            "legacy store must be renamed to the current path"
        );
        assert!(!legacy.exists(), "old directory name must be gone");
        assert_eq!(
            fs::read_to_string(current.join("marker.txt")).unwrap(),
            "legacy store",
            "store contents must survive the rename"
        );
        assert_eq!(get_search_db_paths(Some(repo)).unwrap(), vec![current]);
    });
}

/// When there is no mapping entry, nothing is migrated and no store appears.
#[test]
fn no_mapping_entry_means_no_migration() {
    with_home(|home| {
        let repo = tempfile::tempdir().unwrap();
        let repo = repo.path().canonicalize().unwrap();

        fs::create_dir_all(home.join("stores")).unwrap();
        write_mapping(&repo, &Path::new("/nonexistent/other/repo"));

        demongrep::index::migrate_legacy_global_store_for_test(&repo);
        assert!(!paths::global_db_path(&repo).exists());
    });
}
