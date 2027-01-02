// SPDX-License-Identifier: blessing

//! Internal tests for the `grahm_filter` module.
//!
//! Included from `grahm_filter.rs` via `#[path]` (file module, so the test
//! file sits beside it under `tests/internal/`).

use chrono::Utc;
use grahm::models::{
    FileClassification, FileEntry, FileType, RepositoryMetadata, RepositoryReport, ScanMetadata,
};

use crate::grahm_filter::filter_report;

fn file(relative_path: &str) -> FileEntry {
    FileEntry {
        relative_path: relative_path.to_string(),
        filename: relative_path.rsplit('/').next().unwrap_or("").to_string(),
        extension: None,
        size_bytes: 10,
        file_type: FileType::File,
        is_binary: false,
        is_hidden: false,
        modified_at: Some(Utc::now()),
        language: Some("Rust".to_string()),
        classification: FileClassification::SourceCode,
        content_hash: None,
    }
}

fn report(files: Vec<FileEntry>) -> RepositoryReport {
    RepositoryReport {
        schema_version: "0".to_string(),
        grahm_version: "0".to_string(),
        repository: RepositoryMetadata {
            name: "repo".to_string(),
            root_path: "/repo".to_string(),
            canonical_path: "/repo".to_string(),
        },
        scan_metadata: ScanMetadata {
            grahm_version: "0".to_string(),
            started_at: Utc::now(),
            completed_at: Utc::now(),
            duration_ms: 0,
        },
        statistics: grahm::analysis::analyze_repository(&files, 0, 0, 0),
        languages: Vec::new(),
        frameworks: Vec::new(),
        configurations: Vec::new(),
        files,
        directories: Vec::new(),
        excluded_paths: Vec::new(),
        warnings: Vec::new(),
    }
}

fn set(patterns: &[&str]) -> Option<globset::GlobSet> {
    let mut builder = globset::GlobSetBuilder::new();
    for pattern in patterns {
        builder
            .add(globset::Glob::new(pattern).unwrap_or_else(|e| panic!("bad glob {pattern}: {e}")));
    }
    Some(builder.build().unwrap())
}

fn paths(rep: &RepositoryReport) -> Vec<&str> {
    rep.files.iter().map(|f| f.relative_path.as_str()).collect()
}

#[test]
fn no_filters_keeps_report_unchanged() {
    let mut rep = report(vec![file("a.rs"), file("b/c.rs")]);
    let before = rep.clone();
    filter_report(&mut rep, None, None).unwrap();
    assert_eq!(rep, before);
}

#[test]
fn prefix_keeps_only_matching_files() {
    let mut rep = report(vec![file("keep/a.txt"), file("other/b.txt")]);
    filter_report(&mut rep, Some("keep"), None).unwrap();
    assert_eq!(paths(&rep), ["keep/a.txt"]);
}

#[test]
fn prefix_trims_leading_dotslash() {
    let mut rep = report(vec![file("./keep/a.txt"), file("other/b.txt")]);
    filter_report(&mut rep, Some("./keep"), None).unwrap();
    assert_eq!(paths(&rep), ["./keep/a.txt"]);
}

#[test]
fn glob_keeps_matching_files() {
    let mut rep = report(vec![file("a.rs"), file("b.txt")]);
    filter_report(&mut rep, None, set(&["**/*.rs"]).as_ref()).unwrap();
    assert_eq!(paths(&rep), ["a.rs"]);
}

#[test]
fn multiple_globs_are_ored() {
    let mut rep = report(vec![file("a.rs"), file("b.txt"), file("c.py")]);
    filter_report(&mut rep, None, set(&["*.rs", "*.txt"]).as_ref()).unwrap();
    assert_eq!(paths(&rep), ["a.rs", "b.txt"]);
}

#[test]
fn prefix_and_glob_combine_with_and() {
    let mut rep = report(vec![
        file("keep/a.rs"),
        file("keep/b.txt"),
        file("other/c.rs"),
    ]);
    filter_report(&mut rep, Some("keep"), set(&["**/*.rs"]).as_ref()).unwrap();
    assert_eq!(paths(&rep), ["keep/a.rs"]);
}

#[test]
fn statistics_and_languages_rebuilt_from_survivors() {
    let mut rep = report(vec![file("keep/a.txt"), file("other/b.txt")]);
    filter_report(&mut rep, Some("keep"), None).unwrap();
    assert_eq!(rep.statistics.total_files, 1);
    assert_eq!(rep.statistics.total_bytes, 10);
    assert_eq!(rep.languages.len(), 1);
    assert_eq!(rep.languages[0].file_count, 1);
}

#[test]
fn directories_pruned_to_ancestors_of_survivors() {
    let mut rep = report(vec![file("keep/a.txt"), file("other/b.txt")]);
    rep.directories = vec![
        grahm::models::DirectoryEntry {
            relative_path: "keep".to_string(),
            depth: 1,
            file_count: 1,
            child_dir_count: 0,
        },
        grahm::models::DirectoryEntry {
            relative_path: "other".to_string(),
            depth: 1,
            file_count: 1,
            child_dir_count: 0,
        },
    ];
    filter_report(&mut rep, Some("keep"), None).unwrap();
    assert_eq!(
        rep.directories
            .iter()
            .map(|d| d.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["keep"]
    );
    assert_eq!(rep.statistics.total_directories, 1);
}
