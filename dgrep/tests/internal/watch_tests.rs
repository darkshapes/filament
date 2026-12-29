// SPDX-License-Identifier: blessing

//! Internal tests for the `watch` module.
//!
//! Included from `watch/mod.rs` via `#[path]`, so tests reach the private
//! `FileWatcher::should_ignore`. Requires the crate's `watch` feature.

use std::fs;
use std::time::Duration;

use tempfile::tempdir;

use crate::watch::FileWatcher;

#[test]
fn test_should_ignore() {
    let dir = tempdir().unwrap();
    let watcher = FileWatcher::new(dir.path().to_path_buf());

    // Create some test paths
    let git_path = dir.path().join(".git/config");
    let node_modules_path = dir.path().join("node_modules/foo");
    let dll_path = dir.path().join("test.dll");
    let exe_path = dir.path().join("test.exe");
    let lock_path = dir.path().join("Cargo.lock");
    let rs_path = dir.path().join("src/main.rs");

    assert!(watcher.should_ignore(&git_path));
    assert!(watcher.should_ignore(&node_modules_path));
    assert!(watcher.should_ignore(&dll_path));
    assert!(watcher.should_ignore(&exe_path));
    assert!(watcher.should_ignore(&lock_path));
    assert!(!watcher.should_ignore(&rs_path));
}

#[test]
#[ignore] // Requires actual filesystem events
fn test_file_watcher() {
    let dir = tempdir().unwrap();
    let mut watcher = FileWatcher::new(dir.path().to_path_buf());

    watcher.start(100).unwrap();

    // Create a file
    let test_file = dir.path().join("test.rs");
    fs::write(&test_file, "fn main() {}").unwrap();

    // Wait for events
    std::thread::sleep(Duration::from_millis(200));
    let events = watcher.poll_events();

    assert!(!events.is_empty());
}
