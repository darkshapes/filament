// SPDX-License-Identifier: blessing
//! Stage 3 pipe tests: bounded output. `--json-metadata` keeps only triage
//! fields; `--max-bytes` trims content first, then drops trailing results, and
//! records what was cut in an honest `truncated` key. Hermetic: documents are
//! built with `render::search_json_value` from in-memory products.

mod hermetic;

use fila_cli::budget;
use fila_cli::dgrep::{SearchProducts, SearchTimings};
use fila_cli::render;

fn big_result(content: &str, score: f32) -> dgrep::SearchResult {
    dgrep::SearchResult {
        id: 0,
        content: content.into(),
        path: "src/lib.rs".into(),
        start_line: 1,
        end_line: 2,
        kind: "function".into(),
        signature: None,
        docstring: None,
        context: None,
        hash: "h".into(),
        distance: 0.0,
        score,
        context_prev: None,
        context_next: None,
    }
}

fn products_with(results: Vec<dgrep::SearchResult>) -> SearchProducts {
    SearchProducts {
        query: "q".into(),
        results,
        timings: Some(SearchTimings {
            total_ms: 1,
            embed_ms: 1,
            search_ms: 1,
            rerank_ms: None,
        }),
        candidates_applied: None,
    }
}

#[test]
fn unbounded_document_has_no_truncated_key() {
    let _iso = hermetic::isolate();
    let doc = render::search_json_value(&products_with(vec![big_result("hello", 0.9)]), None);
    let mut doc = doc;
    let record = budget::apply(&mut doc, usize::MAX);
    assert!(record.is_none());
    assert!(
        doc.get("truncated").is_none(),
        "nothing was cut; do not claim it"
    );
}

#[test]
fn json_metadata_keeps_triage_fields_only() {
    let _iso = hermetic::isolate();
    let mut result = big_result("export function Header() {}", 0.9);
    result.path = "src/components/Header.jsx".into();
    result.start_line = 2;
    result.end_line = 5;
    result.kind = "function".into();
    result.signature = Some("function Header()".into());
    result.context_prev = Some("// before".into());
    result.context_next = Some("// after".into());

    let mut doc = render::search_json_value(&products_with(vec![result]), None);
    budget::keep_metadata_only(&mut doc);

    let keys: Vec<&str> = doc["results"][0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        ["path", "start_line", "end_line", "kind", "score"],
        "metadata-only results keep exactly the triage fields"
    );
    assert_eq!(doc["results"][0]["path"], "src/components/Header.jsx");
    assert_eq!(doc["results"][0]["start_line"], 2);
    assert_eq!(doc["results"][0]["end_line"], 5);
}

#[test]
fn json_metadata_keeps_every_result() {
    let _iso = hermetic::isolate();
    let results: Vec<_> = (0..5)
        .map(|i| big_result(&format!("chunk {i}"), 0.5))
        .collect();
    let mut doc = render::search_json_value(&products_with(results), None);
    budget::keep_metadata_only(&mut doc);
    let kept = doc["results"].as_array().unwrap().len();
    assert_eq!(kept, 5, "compaction never drops results, only fields");
}

#[test]
fn bound_holds_for_oversized_content() {
    let _iso = hermetic::isolate();
    let huge = "a".repeat(100_000);
    let mut doc = render::search_json_value(&products_with(vec![big_result(&huge, 0.9)]), None);

    let bound = 2_000;
    let record = budget::apply(&mut doc, bound);

    assert!(record.content, "content must be reported as truncated");
    assert_eq!(record.results, 0, "one small result still fits");
    let emitted = doc.to_string().len() + 1;
    assert!(
        emitted <= bound,
        "emitted document is {emitted} bytes, bound is {bound}"
    );
}

#[test]
fn content_is_trimmed_before_results_are_dropped() {
    let _iso = hermetic::isolate();
    // Three fat results: a generous bound trims content only; a tight one also drops.
    let fat: Vec<dgrep::SearchResult> = (0..3)
        .map(|i| big_result(&"a".repeat(50_000), 0.9 - i as f32 / 10.0))
        .collect();

    let mut generous = render::search_json_value(&products_with(fat.clone()), None);
    let record = budget::apply(&mut generous, 4_000);
    assert!(record.content);
    assert_eq!(record.results, 0, "all three fit once content is trimmed");
    assert_eq!(generous["results"].as_array().unwrap().len(), 3);

    let mut tight = render::search_json_value(&products_with(fat), None);
    // Content halving bottoms out at 1 byte per result; only a sub-skeleton
    // bound forces result drops.
    let record = budget::apply(&mut tight, 300);
    assert!(record.results > 0, "tight bound must drop trailing results");
    let kept = tight["results"].as_array().unwrap().len();
    assert!(kept < 3, "some results were dropped, kept {kept}");
}

#[test]
fn truncated_key_reports_what_was_cut() {
    let _iso = hermetic::isolate();
    let mut doc = render::search_json_value(
        &products_with(vec![
            big_result(&"a".repeat(50_000), 0.9),
            big_result(&"a".repeat(50_000), 0.4),
        ]),
        None,
    );
    budget::apply(&mut doc, 300);

    let truncated = doc["truncated"]
        .as_object()
        .expect("truncated must be present");
    assert_eq!(
        truncated.len(),
        2,
        "truncated is exactly {{content, results}}"
    );
    assert_eq!(truncated["content"], true);
    assert!(truncated["results"].as_u64().unwrap() >= 1);
}

#[test]
fn dropped_results_are_trailing_by_score() {
    let _iso = hermetic::isolate();
    // Scores descend; the dropped tail must be the weakest hits.
    let results: Vec<dgrep::SearchResult> = (0..10)
        .map(|i| big_result(&"a".repeat(20_000), 1.0 - i as f32 / 10.0))
        .collect();
    let mut doc = render::search_json_value(&products_with(results), None);
    budget::apply(&mut doc, 1_000);

    let kept = doc["results"].as_array().unwrap();
    let scores: Vec<f64> = kept.iter().map(|r| r["score"].as_f64().unwrap()).collect();
    assert!(
        scores.windows(2).all(|w| w[0] >= w[1]),
        "kept results must stay sorted by score desc: {scores:?}"
    );
    assert!(!scores.is_empty(), "the strongest hit always survives");
}

#[test]
fn already_fitting_document_is_untouched() {
    let _iso = hermetic::isolate();
    let doc = render::search_json_value(&products_with(vec![big_result("tiny", 0.9)]), None);
    let before = doc.to_string();
    let mut doc = doc;
    let bound = before.len() + 1; // exactly the emitted size
    let record = budget::apply(&mut doc, bound);
    assert!(record.is_none());
    assert_eq!(
        doc.to_string(),
        before,
        "an exactly-fitting document is untouched"
    );
}

#[test]
fn bound_below_the_skeleton_keeps_nothing_but_stays_honest() {
    let _iso = hermetic::isolate();
    // A bound under the document skeleton (schema_version, query, timing): every
    // result is dropped and the record says so; the CLI must not pretend the
    // bound was met when the envelope alone exceeds it.
    let mut doc = render::search_json_value(
        &products_with(vec![
            big_result(&"a".repeat(1_000), 0.9),
            big_result(&"a".repeat(1_000), 0.5),
        ]),
        None,
    );
    let record = budget::apply(&mut doc, 10);
    assert_eq!(doc["results"].as_array().unwrap().len(), 0);
    assert_eq!(record.results, 2);
    assert_eq!(doc["truncated"]["results"], 2);
}
