// SPDX-License-Identifier: blessing

//! Internal tests for the `dgrep` module's glob filter (plan:
//! .plans/search-filter-glob.md): `build_glob_set` + `apply_glob_filter`.

use crate::dgrep::{apply_glob_filter, build_glob_set};

pub(crate) use crate::dgrep::SearchResult;

fn result(path: &str) -> SearchResult {
    SearchResult {
        id: 0,
        content: String::new(),
        path: path.to_string(),
        start_line: 1,
        end_line: 2,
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

fn pats(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn kept(paths: &[&str], globs: &[&str]) -> Vec<String> {
    let set = build_glob_set(&pats(globs)).unwrap();
    apply_glob_filter(paths.iter().map(|p| result(p)).collect(), &set)
        .into_iter()
        .map(|r| r.path)
        .collect()
}

#[test]
fn empty_glob_set_is_a_noop() {
    assert_eq!(kept(&["src/a.rs", "b.md"], &[]), vec!["src/a.rs", "b.md"]);
}

#[test]
fn keeps_only_matching_paths() {
    assert_eq!(
        kept(&["src/a.rs", "docs/b.md"], &["src/*.rs"]),
        vec!["src/a.rs"]
    );
}

#[test]
fn globstar_matches_nested_paths() {
    assert_eq!(
        kept(&["src/a/b/c.rs", "c.rs"], &["src/**/*.rs"]),
        vec!["src/a/b/c.rs"]
    );
}

#[test]
fn multiple_patterns_are_or_ed() {
    let out = kept(
        &["src/a.rs", "tests/b.rs", "docs/c.md"],
        &["src/*.rs", "tests/*.rs"],
    );
    assert_eq!(out, vec!["src/a.rs", "tests/b.rs"]);
}

#[test]
fn leading_dot_slash_is_stripped_before_matching() {
    assert_eq!(kept(&["./src/a.rs"], &["src/*.rs"]), vec!["./src/a.rs"]);
}

#[test]
fn invalid_pattern_is_an_error_not_a_pass_through() {
    let err = build_glob_set(&pats(&["src/[a"])).unwrap_err().to_string();
    assert!(
        err.contains("--filter-glob"),
        "error must name the flag: {err}"
    );
    assert!(err.contains("src/[a"), "error must echo the pattern: {err}");
}
