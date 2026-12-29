// SPDX-License-Identifier: blessing

//! Internal tests for the `file` module (walker and ignore rules).
//!
//! Included from `file/mod.rs` via `#[path]`.

use std::fs;

use tempfile::TempDir;

use crate::file::{FileWalker, Language};

#[test]
fn test_file_walker_basic() {
    let dir = TempDir::new().unwrap();

    // Create some test files
    fs::write(dir.path().join("test.rs"), "fn main() {}").unwrap();
    fs::write(dir.path().join("test.py"), "print('hello')").unwrap();
    fs::write(dir.path().join("README.md"), "# Test").unwrap();

    let walker = FileWalker::new(dir.path());
    let (files, stats) = walker.walk().unwrap();

    assert_eq!(files.len(), 3);
    assert_eq!(stats.indexable_files, 3);
}

#[test]
fn test_skip_binary_files() {
    let dir = TempDir::new().unwrap();

    // Create text file
    fs::write(dir.path().join("test.txt"), "hello world").unwrap();

    // Create binary file
    fs::write(dir.path().join("test.bin"), [0u8, 1, 2, 3, 255]).unwrap();

    let walker = FileWalker::new(dir.path());
    let (files, stats) = walker.walk().unwrap();

    // Should only get the text file
    assert_eq!(files.len(), 1);
    assert!(stats.skipped_binary > 0);
}

#[test]
fn test_language_detection() {
    let dir = TempDir::new().unwrap();

    fs::write(dir.path().join("main.rs"), "fn main() {}").unwrap();
    fs::write(dir.path().join("script.py"), "pass").unwrap();
    fs::write(dir.path().join("app.js"), "console.log()").unwrap();

    let walker = FileWalker::new(dir.path());
    let (files, stats) = walker.walk().unwrap();

    assert_eq!(files.len(), 3);
    assert_eq!(stats.files_by_language.get(&Language::Rust), Some(&1));
    assert_eq!(stats.files_by_language.get(&Language::Python), Some(&1));
    assert_eq!(stats.files_by_language.get(&Language::JavaScript), Some(&1));
}

#[test]
fn test_excluded_directories() {
    let dir = TempDir::new().unwrap();

    // Create file in excluded directory
    let node_modules = dir.path().join("node_modules");
    fs::create_dir(&node_modules).unwrap();
    fs::write(node_modules.join("package.js"), "test").unwrap();

    // Create normal file
    fs::write(dir.path().join("index.js"), "test").unwrap();

    let walker = FileWalker::new(dir.path());
    let (files, _) = walker.walk().unwrap();

    // Should only get index.js, not the node_modules file
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path.file_name().unwrap(), "index.js");
}

#[test]
fn test_filaignore_and_dgrepignore() {
    let dir = TempDir::new().unwrap();

    fs::write(dir.path().join("keep.rs"), "fn main() {}").unwrap();
    fs::write(dir.path().join("via_filaignore.rs"), "x").unwrap();
    fs::write(dir.path().join("via_dgrepignore.rs"), "x").unwrap();

    fs::write(dir.path().join(".filaignore"), "via_filaignore.rs\n").unwrap();
    fs::write(dir.path().join(".dgrepignore"), "via_dgrepignore.rs\n").unwrap();

    let walker = FileWalker::new(dir.path());
    let (files, _) = walker.walk().unwrap();

    let names: Vec<&str> = files
        .iter()
        .map(|f| f.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec!["keep.rs"],
        "both .filaignore and .dgrepignore must be honored"
    );
}

#[test]
fn test_filaignore_directory_pattern() {
    let dir = TempDir::new().unwrap();

    fs::write(dir.path().join("keep.py"), "x").unwrap();
    let vendored = dir.path().join("vendor");
    fs::create_dir(&vendored).unwrap();
    fs::write(vendored.join("dep.py"), "x").unwrap();

    fs::write(dir.path().join(".filaignore"), "vendor/\n").unwrap();

    let walker = FileWalker::new(dir.path());
    let (files, _) = walker.walk().unwrap();

    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path.file_name().unwrap(), "keep.py");
}
