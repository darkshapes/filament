// SPDX-License-Identifier: blessing
//! Stage 1 pipe tests: `trace --attached` consumes `fila search -f json`
//! documents. Hermetic: no DB, no model, no network, no subprocess; the graph
//! comes from a grahm fixture and seeds from in-memory documents.

mod hermetic;

use std::path::PathBuf;

use fila_cli::attached::{self, AttachedSearch};
use fila_cli::unify;
use fila_hash::schema::DOCUMENT_SCHEMA_VERSION;

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("grahm")
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// A minimal valid search document, versioned at the consumer's schema.
fn search_doc() -> serde_json::Value {
    serde_json::json!({
        "schema_version": DOCUMENT_SCHEMA_VERSION,
        "query": "process_batch",
        "results": [{
            "path": "worker/src/processor.rs",
            "start_line": 1,
            "end_line": 4,
            "kind": "Function",
            "content": "pub fn process_batch() {}",
            "score": 0.9
        }],
        "timing": null
    })
}

// ---------------------------------------------------------------------------
// 1.2/1.3 stdin seam: schema validation
// ---------------------------------------------------------------------------

#[test]
fn parses_a_valid_search_document() {
    let raw = serde_json::to_vec(&search_doc()).unwrap();
    let attached = attached::parse(&raw).unwrap();
    assert_eq!(attached.query, "process_batch");
    assert_eq!(attached.results.len(), 1);
}

#[test]
fn rejects_a_schema_version_mismatch_naming_both_versions() {
    let mut doc = search_doc();
    let other = DOCUMENT_SCHEMA_VERSION + 1;
    doc["schema_version"] = serde_json::json!(other);
    let raw = serde_json::to_vec(&doc).unwrap();
    let err = attached::parse(&raw).unwrap_err().to_string();
    assert!(
        err.contains("producer"),
        "error must name the producer: {err}"
    );
    assert!(
        err.contains(&format!("v{other}")),
        "error must name producer version: {err}"
    );
    assert!(
        err.contains(&format!("consumes v{DOCUMENT_SCHEMA_VERSION}")),
        "error must name consumer version: {err}"
    );
}

#[test]
fn rejects_a_document_missing_schema_version() {
    let mut doc = search_doc();
    doc.as_object_mut().unwrap().remove("schema_version");
    let raw = serde_json::to_vec(&doc).unwrap();
    let err = attached::parse(&raw).unwrap_err().to_string();
    assert!(err.contains("schema_version"), "clear error: {err}");
}

#[test]
fn rejects_a_non_search_document() {
    let raw = format!(r#"{{"schema_version": {DOCUMENT_SCHEMA_VERSION}, "paths": []}}"#);
    let err = attached::parse(raw.as_bytes()).unwrap_err().to_string();
    assert!(err.contains("not a search document"), "clear error: {err}");
}

#[test]
fn rejects_invalid_json() {
    let err = attached::parse(b"not json").unwrap_err().to_string();
    assert!(err.contains("not valid JSON"), "clear error: {err}");
}

#[test]
fn rejects_a_document_with_no_results() {
    let mut doc = search_doc();
    doc["results"] = serde_json::json!([]);
    let raw = serde_json::to_vec(&doc).unwrap();
    let err = attached::parse(&raw).unwrap_err().to_string();
    assert!(err.contains("no results"), "clear error: {err}");
}

// ---------------------------------------------------------------------------
// 1.4/1.5 round-trip: search document shapes -> trace seeds
// ---------------------------------------------------------------------------

#[tokio::test]
async fn attached_document_seeds_the_traversal_on_the_fixture() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");

    // The exact JSON shape `render::search_json_value` emits for one hit:
    // dgrep 0-based, end-exclusive lines.
    let raw = serde_json::to_vec(&search_doc()).unwrap();
    let attached = attached::parse(&raw).unwrap();
    let products = unify::trace_from_results(
        &repo,
        &attached.query,
        &attached.to_results(),
        None,
        false,
        None,
    )
    .await
    .unwrap();

    let names: Vec<&str> = products.seeds.iter().map(|s| s.name.as_str()).collect();
    assert!(
        names.contains(&"process_batch"),
        "expected a `process_batch` seed, got {names:?}"
    );
    assert_eq!(products.query, "process_batch");
}

#[tokio::test]
async fn a_nonmatching_hit_yields_no_seeds_instead_of_failing() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");

    let mut doc = search_doc();
    doc["results"][0]["path"] = serde_json::json!("does/not/exist.rs");
    let raw = serde_json::to_vec(&doc).unwrap();
    let attached: AttachedSearch = attached::parse(&raw).unwrap();
    let products = unify::trace_from_results(
        &repo,
        &attached.query,
        &attached.to_results(),
        None,
        false,
        None,
    )
    .await
    .unwrap();

    assert!(
        products.seeds.is_empty(),
        "no seeds expected: {:?}",
        products.seeds
    );
    assert!(products.required_by.is_empty());
}

/// Line math stays in `Location::from_search_result`: a hit converted from an
/// attached document must land on the same symbol as the native hit.
#[test]
fn line_conversion_matches_the_native_search_boundary() {
    let native = dgrep::SearchResult {
        id: 0,
        content: String::new(),
        path: "worker/src/processor.rs".into(),
        start_line: 1,
        end_line: 4,
        kind: "Function".into(),
        signature: None,
        docstring: None,
        context: None,
        hash: String::new(),
        distance: 0.0,
        score: 0.9,
        context_prev: None,
        context_next: None,
    };
    let attached_result = AttachedSearch {
        query: "q".into(),
        results: vec![attached::AttachedResult {
            path: "worker/src/processor.rs".into(),
            start_line: 1,
            end_line: 4,
            kind: "Function".into(),
            content: String::new(),
            score: 0.9,
        }],
    };
    let converted = attached_result.to_results().remove(0);
    assert_eq!(
        unify::Location::from_search_result(&native),
        unify::Location::from_search_result(&converted),
        "attached and native hits must convert identically"
    );
}
