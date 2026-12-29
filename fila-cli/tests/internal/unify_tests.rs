// SPDX-License-Identifier: blessing

//! Internal tests for the `unify` module.
//!
//! Included from `unify/mod.rs` via `#[path]`, so tests keep access to the
//! module's items through plain `use crate::unify::...` paths.

use crate::dgrep::SearchResult;
use crate::unify::{normalize_rel_path, Location};

#[test]
fn normalizes_chunk_paths() {
    assert_eq!(normalize_rel_path("./src/main.rs"), "src/main.rs");
    assert_eq!(normalize_rel_path("src\\main.rs"), "src/main.rs");
    assert_eq!(normalize_rel_path("src/main.rs"), "src/main.rs");
}

#[test]
fn search_result_lines_become_1_based_inclusive() {
    let r = test_result("./src/auth.py", 6, 8);
    let loc = Location::from_search_result(&r);
    assert_eq!(loc.path, "src/auth.py");
    assert_eq!(loc.start_line, 7);
    assert_eq!(loc.end_line, 8);
    assert!(loc.contains_line(7));
    assert!(loc.contains_line(8));
    assert!(!loc.contains_line(9));
}

fn test_result(path: &str, start_line: usize, end_line: usize) -> SearchResult {
    SearchResult {
        id: 0,
        content: String::new(),
        path: path.to_string(),
        start_line,
        end_line,
        kind: "Function".to_string(),
        signature: None,
        docstring: None,
        context: None,
        hash: String::new(),
        distance: 0.0,
        score: 0.5,
        context_prev: None,
        context_next: None,
    }
}
