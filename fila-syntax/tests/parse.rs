// SPDX-License-Identifier: blessing

//! Parse entry points: source/file parsing, error variants, and option enforcement.

use std::path::Path;
use std::time::Duration;

use fila_syntax::{parse_file, parse_source, LanguageId, ParseError, ParseOptions};

#[test]
fn parses_rust_source() {
    let source = "fn main() { println!(\"hi\"); }";
    let parsed = parse_source(source, LanguageId::Rust, &ParseOptions::new()).unwrap();

    assert_eq!(parsed.language(), LanguageId::Rust);
    assert!(!parsed.has_errors());
    assert_eq!(parsed.source(), source);
    assert_eq!(parsed.path(), None);
    assert_eq!(parsed.path_display(), "<memory>");
    assert_eq!(parsed.root_node().kind(), "source_file");
}

#[test]
fn parses_python_source() {
    let parsed = parse_source(
        "def hello():\n    print('hi')\n",
        LanguageId::Python,
        &ParseOptions::new(),
    )
    .unwrap();
    assert!(!parsed.has_errors());
}

#[test]
fn syntax_errors_are_reported_not_rejected() {
    let parsed = parse_source("fn incomplete(", LanguageId::Rust, &ParseOptions::new()).unwrap();
    assert!(parsed.has_errors());
}

#[test]
fn node_text_matches_source_slice() {
    let source = "fn hello_world() {}";
    let parsed = parse_source(source, LanguageId::Rust, &ParseOptions::new()).unwrap();

    let root = parsed.root_node();
    let func = root.child(0).unwrap();
    let name = func.child_by_field_name("name").unwrap();
    assert_eq!(parsed.node_text(&name), "hello_world");
}

#[test]
fn out_of_bounds_node_text_is_empty() {
    let parsed = parse_source("fn main() {}", LanguageId::Rust, &ParseOptions::new()).unwrap();
    let root = parsed.tree().root_node();
    let byte_len = root.end_byte();
    // A node whose start is valid but whose end runs past the source end.
    let truncated = parsed
        .tree()
        .root_node()
        .descendant_for_byte_range(0, byte_len);
    assert!(truncated.is_some());
    assert_ne!(parsed.node_text(&truncated.unwrap()), "");
    // The guard rejects ranges that exceed the source, even when start <= end.
    assert_eq!(parsed.node_text_at(0, byte_len + 10), "");
}

#[test]
fn source_size_cap_applies_to_memory_sources() {
    let opts = ParseOptions::new().with_max_file_size(10);
    let err = parse_source("this is way too long", LanguageId::Rust, &opts).unwrap_err();
    match err {
        ParseError::FileTooLarge { size, max_size, .. } => {
            assert_eq!(max_size, 10);
            assert!(size > max_size);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn timeout_aborts_a_huge_parse() {
    // A 0-duration timeout means the deadline has already passed, so the first
    // progress-callback invocation aborts the parse. The input only needs to be
    // big enough that tree-sitter invokes the callback (it checks periodically).
    let source = format!("{}1", "(".repeat(1_000_000));
    let opts = ParseOptions::new().with_timeout(Duration::ZERO);
    let err = parse_source(&source, LanguageId::Rust, &opts).unwrap_err();
    assert!(matches!(err, ParseError::Timeout { .. }), "{err:?}");
}

#[test]
fn parses_file_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "fn main() {}").unwrap();

    let parsed = parse_file(&path, LanguageId::Rust, &ParseOptions::new()).unwrap();
    assert_eq!(parsed.path(), Some(path.as_path()));
    assert!(!parsed.has_errors());
    assert_eq!(parsed.byte_len(), "fn main() {}".len());
}

#[test]
fn parses_file_with_invalid_utf8_lossily() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("weird.rs");
    std::fs::write(&path, [b'f', b'n', 0xFF, b'(', b')']).unwrap();

    let parsed = parse_file(&path, LanguageId::Rust, &ParseOptions::new()).unwrap();
    assert!(parsed.source().contains('\u{fffd}'));
}

#[test]
fn file_size_cap_applies_before_reading() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.rs");
    std::fs::write(&path, "fn main() {}").unwrap();

    let opts = ParseOptions::new().with_max_file_size(4);
    let err = parse_file(&path, LanguageId::Rust, &opts).unwrap_err();
    assert!(matches!(err, ParseError::FileTooLarge { .. }), "{err:?}");
}

#[test]
fn missing_file_is_an_io_error() {
    let err = parse_file(
        Path::new("/nonexistent/file.rs"),
        LanguageId::Rust,
        &ParseOptions::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ParseError::Io { .. }), "{err:?}");
}
