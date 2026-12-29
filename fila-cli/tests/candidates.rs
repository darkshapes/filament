// SPDX-License-Identifier: blessing
//! Stage 2 pipe tests: `search --narrow` narrows retrieval to a
//! candidate allowlist. Hermetic: no DB, no model, no network, no subprocess.
//!
//! Two layers are covered:
//! - document parsing: architecture artifact, bare path list, schema mismatch,
//!   empty allowlist, malformed shapes;
//! - application: the allowlist keeps only its files, prefixes match directories,
//!   and a disjoint allowlist is detectable before any retrieval runs.

use std::path::Path;

use fila_cli::candidates::CandidateSet;
use grahm::architecture::ARCHITECTURE_SCHEMA_VERSION;

/// A minimal architecture document carrying one path per supported section.
fn architecture_doc() -> serde_json::Value {
    serde_json::json!({
        "schema_version": ARCHITECTURE_SCHEMA_VERSION,
        "hotspots": [{ "file_path": "worker/src/processor.rs", "name": "process_batch" }],
        "entry_points": [{ "file_path": "worker/src/main.rs" }],
        "api_routes": [{ "file_path": "api/app.py", "path_pattern": "/health" }],
        "layers": [{ "directory_paths": ["ts_service/src", "billing"] }],
    })
}

fn parse(doc: &serde_json::Value) -> CandidateSet {
    CandidateSet::parse(&serde_json::to_vec(doc).unwrap()).expect("document must parse")
}

// ---------------------------------------------------------------------------
// Allowlist extraction, one section at a time
// ---------------------------------------------------------------------------

#[test]
fn extracts_every_path_bearing_section() {
    let set = parse(&architecture_doc());
    for expected in [
        "worker/src/processor.rs",
        "worker/src/main.rs",
        "api/app.py",
        "ts_service/src",
        "billing",
    ] {
        assert!(
            set.entries.iter().any(|e| e == expected),
            "missing allowlist entry {expected}, got {:?}",
            set.entries
        );
    }
}

#[test]
fn a_section_alone_is_enough() {
    let doc = serde_json::json!({
        "schema_version": ARCHITECTURE_SCHEMA_VERSION,
        "entry_points": [{ "file_path": "gateway/main.go" }],
    });
    assert_eq!(parse(&doc).entries, vec!["gateway/main.go".to_string()]);
}

#[test]
fn a_hotspot_without_a_file_is_skipped_not_fatal() {
    // `ComponentHotspot.file_path` is optional: an unnamed symbol still counts.
    let doc = serde_json::json!({
        "schema_version": ARCHITECTURE_SCHEMA_VERSION,
        "hotspots": [
            { "file_path": null, "name": "anonymous" },
            { "file_path": "native/fast_hash.cpp", "name": "hash" }
        ],
    });
    assert_eq!(
        parse(&doc).entries,
        vec!["native/fast_hash.cpp".to_string()]
    );
}

#[test]
fn duplicate_and_unnormalized_paths_collapse() {
    let doc = serde_json::json!({
        "schema_version": ARCHITECTURE_SCHEMA_VERSION,
        "hotspots": [{ "file_path": "./worker/src/processor.rs" }],
        "entry_points": [{ "file_path": "worker/src/processor.rs" }],
    });
    assert_eq!(
        parse(&doc).entries,
        vec!["worker/src/processor.rs".to_string()]
    );
}

#[test]
fn a_trailing_separator_does_not_create_a_duplicate() {
    let doc = serde_json::json!({
        "schema_version": ARCHITECTURE_SCHEMA_VERSION,
        "hotspots": [{ "file_path": "worker/src/main.rs" }],
        "layers": [{ "directory_paths": ["worker/src/", "worker/src"] }],
    });
    assert_eq!(
        parse(&doc).entries,
        vec!["worker/src/main.rs".to_string(), "worker/src".to_string()]
    );
}

// ---------------------------------------------------------------------------
// Bare path lists (jq-built allowlists)
// ---------------------------------------------------------------------------

#[test]
fn accepts_a_bare_paths_document() {
    let doc = serde_json::json!({ "paths": ["src/a.rs", "src/b.rs"] });
    assert_eq!(
        parse(&doc).entries,
        vec!["src/a.rs".to_string(), "src/b.rs".to_string()]
    );
}

#[test]
fn accepts_a_bare_array() {
    let doc = serde_json::json!(["src/a.rs", "src/b.rs"]);
    assert_eq!(parse(&doc).entries.len(), 2);
}

// ---------------------------------------------------------------------------
// Errors: no silent pass-through
// ---------------------------------------------------------------------------

#[test]
fn an_empty_allowlist_is_an_error() {
    let doc = serde_json::json!({ "schema_version": ARCHITECTURE_SCHEMA_VERSION });
    let err = CandidateSet::parse(&serde_json::to_vec(&doc).unwrap())
        .unwrap_err()
        .to_string();
    assert!(err.contains("no usable paths"), "clear error: {err}");
}

#[test]
fn a_schema_mismatch_names_both_versions() {
    let mut doc = architecture_doc();
    doc["schema_version"] = serde_json::json!("9.9");
    let err = CandidateSet::parse(&serde_json::to_vec(&doc).unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("v9.9"),
        "error must name the document version: {err}"
    );
    assert!(
        err.contains(ARCHITECTURE_SCHEMA_VERSION),
        "error must name the consumed version: {err}"
    );
}

#[test]
fn a_missing_schema_version_is_an_error() {
    let mut doc = architecture_doc();
    doc.as_object_mut().unwrap().remove("schema_version");
    let err = CandidateSet::parse(&serde_json::to_vec(&doc).unwrap())
        .unwrap_err()
        .to_string();
    assert!(err.contains("schema_version"), "clear error: {err}");
}

#[test]
fn a_malformed_section_is_an_error() {
    let doc = serde_json::json!({
        "schema_version": ARCHITECTURE_SCHEMA_VERSION,
        "hotspots": "not an array",
    });
    let err = CandidateSet::parse(&serde_json::to_vec(&doc).unwrap())
        .unwrap_err()
        .to_string();
    assert!(err.contains("must be an array"), "clear error: {err}");
}

#[test]
fn invalid_json_is_an_error() {
    let err = CandidateSet::parse(b"not json").unwrap_err().to_string();
    assert!(err.contains("not valid JSON"), "clear error: {err}");
}

#[test]
fn a_missing_file_is_an_error() {
    let err = CandidateSet::load("does/not/exist.json")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("cannot read candidate document"),
        "clear error: {err}"
    );
}

// ---------------------------------------------------------------------------
// Application: the allowlist keeps its files and nothing else
// ---------------------------------------------------------------------------

/// The retrieval outcome the search pipeline sees: one chunk per file.
fn chunks() -> Vec<(u32, &'static str)> {
    vec![
        (1, "worker/src/processor.rs"),
        (2, "worker/src/main.rs"),
        (3, "ts_service/src/a.ts"),
        (4, "billing/BillingController.java"),
        (5, "docs/README.md"),
    ]
}

/// Mirrors the pipeline's pre-rerank narrowing over fused chunk ids.
fn keep(set: &CandidateSet, chunks: &[(u32, &'static str)]) -> Vec<u32> {
    chunks
        .iter()
        .filter(|(_, path)| set.contains(path))
        .map(|(id, _)| *id)
        .collect()
}

#[test]
fn the_allowlist_drops_every_non_candidate_file() {
    let set = parse(&architecture_doc());
    assert_eq!(keep(&set, &chunks()), vec![1, 2, 3, 4]);
}

#[test]
fn a_directory_entry_covers_the_files_under_it() {
    let doc = serde_json::json!({ "paths": ["worker"] });
    let set = parse(&doc);
    assert_eq!(keep(&set, &chunks()), vec![1, 2]);
}

#[test]
fn a_file_entry_does_not_match_a_sibling_prefix() {
    // `worker/src/processor` must not swallow `worker/src/processor_extra.rs`.
    let doc = serde_json::json!({ "paths": ["worker/src/processor"] });
    let set = parse(&doc);
    assert!(!set.contains("worker/src/processor.rs"));
    assert!(!set.contains("worker/src/processor_extra.rs"));
}

#[test]
fn an_absolute_index_path_matches_a_relative_entry() {
    let doc = serde_json::json!({ "paths": ["worker/src/processor.rs"] });
    let set = parse(&doc);
    let root = Path::new("/repo");
    let indexed = vec!["/repo/worker/src/processor.rs".to_string()];
    assert!(
        set.overlaps_rooted(&indexed, root),
        "index path must match its entry"
    );
    assert!(!set.overlaps_rooted(&["/repo/docs/README.md".into()], root));
}

#[test]
fn a_disjoint_allowlist_is_detectable_before_retrieval() {
    let doc = serde_json::json!({ "paths": ["nowhere/at/all.rs"] });
    let set = parse(&doc);
    let indexed: Vec<String> = chunks().into_iter().map(|(_, p)| p.to_string()).collect();
    assert!(
        !set.overlaps_rooted(&indexed, Path::new("/repo")),
        "preflight must report the disjoint allowlist"
    );
}
