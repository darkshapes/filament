// SPDX-License-Identifier: blessing
//! Snippet truncation in the human-readable search renderer.
//!
//! Hermetic: dgrep products are faked in memory; no DB, model, or network.

use fila_cli::dgrep::SearchProducts;
use fila_cli::render;

fn products(content: String) -> SearchProducts {
    SearchProducts {
        query: "q".into(),
        results: vec![dgrep::SearchResult {
            id: 1,
            content,
            path: "src/lib.rs".into(),
            start_line: 1,
            end_line: 2,
            kind: "function".into(),
            signature: None,
            docstring: None,
            context: None,
            hash: "h".into(),
            distance: 0.1,
            score: 0.9,
            context_prev: None,
            context_next: None,
        }],
        timings: None,
        candidates_applied: None,
    }
}

fn snippet_line(text: &str) -> &str {
    text.lines()
        .find(|l| l.starts_with("   ─"))
        .unwrap_or_else(|| panic!("no snippet line in {text}"))
        .trim_start()
}

/// Byte length past the limit must not panic; the cut lands on a glyph edge.
#[test]
fn search_text_truncates_multibyte_snippet_without_panicking() {
    let text =
        render::search_text_value(&products("─".repeat(120)), false, false, false, None, None);
    let head = snippet_line(&text).strip_suffix("...").expect("ellipsized");
    assert_eq!(head.chars().count(), 100, "got {head:?}");
    assert!(head.chars().all(|c| c == '─'));
}

/// Short multibyte content is emitted verbatim, without an ellipsis.
#[test]
fn search_text_keeps_short_multibyte_snippet() {
    let text = render::search_text_value(
        &products("fn ƒ() → ()".into()),
        false,
        false,
        false,
        None,
        None,
    );
    assert!(text.contains("fn ƒ() → ()"), "got {text}");
    assert!(!text.contains("..."), "got {text}");
}
