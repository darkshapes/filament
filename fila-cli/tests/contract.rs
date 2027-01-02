// SPDX-License-Identifier: blessing
//! JSON contract tests (Stage 3.1): pin the exact key sets of every `fila --format json`
//! document, so any added or removed key fails here and forces a `schema_version` bump.
//!
//! Hermetic: no DB, no model, no network, no subprocess. Fixtures come from
//! `grahm/tests/fixtures/`; dgrep products are faked in memory. Each test runs inside
//! `hermetic::isolate()` (Stage 3.2), which asserts the real `~/.dgrep` stays
//! untouched.

mod hermetic;

use std::path::PathBuf;

use fila_cli::dgrep::{IndexProducts, SearchProducts, SearchTimings, StatsProducts};
use fila_cli::grahm::{AnalysisSummary, LanguageSummary};
use fila_cli::render;
use fila_cli::unify::{ImpactedNode, TraceProducts, TraceSeed, ViaEdge};

/// The pinned schema version; documents disagreeing with this fail every test below.
const SCHEMA_VERSION: u64 = fila_hash::schema::DOCUMENT_SCHEMA_VERSION as u64;

// ---------------------------------------------------------------------------
// Key-set assertions: exact top-level and per-object keys, fail on missing and unknown
// ---------------------------------------------------------------------------

fn assert_keys(value: &serde_json::Value, expected: &[&str]) {
    assert_eq!(value.object_key_set(), expected);
}

trait KeySet {
    fn object_key_set(&self) -> Vec<String>;
}

impl KeySet for serde_json::Value {
    fn object_key_set(&self) -> Vec<String> {
        self.as_object()
            .unwrap_or_else(|| panic!("expected a JSON object, got {self}"))
            .keys()
            .cloned()
            .collect()
    }
}

/// Exact top-level key set, `schema_version` first.
fn assert_doc_keys(doc: &serde_json::Value, expected: &[&str]) {
    assert_eq!(
        doc.get("schema_version").and_then(|v| v.as_u64()),
        Some(SCHEMA_VERSION),
        "document must carry schema_version: {SCHEMA_VERSION}"
    );
    let mut actual = doc.object_key_set();
    let version = actual.remove(0);
    assert_eq!(
        version, "schema_version",
        "schema_version must be the first key"
    );
    assert_eq!(actual, expected, "unexpected top-level key set");
}

// ---------------------------------------------------------------------------
// Fixtures / fakes
// ---------------------------------------------------------------------------

fn search_result_with_context() -> dgrep::SearchResult {
    dgrep::SearchResult {
        id: 1,
        content: "export function Header()".into(),
        path: "src/components/Header.jsx".into(),
        start_line: 2,
        end_line: 5,
        kind: "function".into(),
        signature: Some("function Header()".into()),
        docstring: None,
        context: None,
        hash: "abc123".into(),
        distance: 0.1,
        score: 0.9,
        context_prev: Some("// before".into()),
        context_next: Some("// after".into()),
    }
}

fn search_products() -> SearchProducts {
    SearchProducts {
        query: "header component".into(),
        results: vec![
            dgrep::SearchResult {
                score: 0.9,
                ..search_result_with_context()
            },
            dgrep::SearchResult {
                score: 0.4,
                ..search_result_with_context()
            },
        ],
        timings: Some(SearchTimings {
            total_ms: 12,
            embed_ms: 5,
            search_ms: 7,
            rerank_ms: None,
        }),
        candidates_applied: None,
    }
}

fn index_products() -> IndexProducts {
    IndexProducts {
        database_path: PathBuf::from("/repo/.fila.db"),
        model: "minilm-l6-v2".into(),
        dimensions: 384,
        dry_run: false,
        incremental: false,
        files_discovered: 3,
        files_indexed: 3,
        files_unchanged: 0,
        files_deleted: 0,
        chunks_created: 4,
        chunks_in_store: 4,
        fts_documents: 4,
        store_bytes: 4096,
        chunks_enriched: None,
    }
}

fn stats_products() -> StatsProducts {
    StatsProducts {
        database_path: PathBuf::from("/repo/.fila.db"),
        model: "minilm-l6-q".into(),
        chunks: 4,
        files: 3,
        indexed: true,
        dimensions: 384,
        bytes: 4096,
    }
}

/// Report document helper: the config section is always the effective default
/// config with no `fila.toml`, unless a test says otherwise.
fn report_doc(summary: &AnalysisSummary, index: Option<&StatsProducts>) -> serde_json::Value {
    render::report_json_value(summary, index, &default_config(), None, &no_env()).unwrap()
}

fn trace_products() -> TraceProducts {
    let node = ImpactedNode {
        node_id: "sym:s2".into(),
        name: "App".into(),
        kind: "function".into(),
        path: Some("src/App.tsx".into()),
        depth: 1,
        via: vec![ViaEdge {
            kind: "calls".into(),
            depth: 1,
        }],
    };
    TraceProducts {
        query: "header component".into(),
        seeds: vec![TraceSeed {
            origin: "search",
            label: "src/components/Header.jsx:3-5".into(),
            node_id: "sym:s1".into(),
            name: "Header".into(),
            kind: "function".into(),
            direct_dependents: vec![node.clone()],
            total_impacted: 1,
        }],
        required_by: vec![node.clone()],
        depends_on: vec![node],
    }
}

fn summary() -> AnalysisSummary {
    AnalysisSummary {
        repository: "fixture_a_react".into(),
        total_files: 5,
        total_bytes: 1234,
        languages: vec![LanguageSummary {
            language: "TypeScript".into(),
            file_count: 3,
            total_bytes: 900,
        }],
        frameworks: vec!["react".into()],
        architecture: None,
    }
}

// ---------------------------------------------------------------------------
// search
// ---------------------------------------------------------------------------

#[test]
fn search_document_pins_key_sets() {
    let _iso = hermetic::isolate();
    let doc = render::search_json_value(&search_products(), None);
    assert_doc_keys(&doc, &["query", "results", "timing"]);

    for r in doc["results"].as_array().unwrap() {
        assert_keys(
            r,
            &[
                "path",
                "start_line",
                "end_line",
                "kind",
                "content",
                "score",
                "signature",
                "context_prev",
                "context_next",
            ],
        );
    }
    assert_keys(&doc["timing"], &["total_ms", "embed_ms", "search_ms"]);
}

#[test]
fn search_document_omits_absent_optionals() {
    let _iso = hermetic::isolate();
    let products = SearchProducts {
        query: "q".into(),
        results: vec![dgrep::SearchResult {
            signature: None,
            context_prev: None,
            context_next: None,
            ..search_result_with_context()
        }],
        timings: None,
        candidates_applied: None,
    };
    let doc = render::search_json_value(&products, None);
    assert_doc_keys(&doc, &["query", "results", "timing"]);
    assert!(doc["timing"].is_null(), "timing is null when not requested");

    let r = &doc["results"][0];
    assert_keys(
        r,
        &["path", "start_line", "end_line", "kind", "content", "score"],
    );
    assert!(r.get("signature").is_none());
    assert!(r.get("context_prev").is_none());
    assert!(r.get("context_next").is_none());
}

#[test]
fn search_document_reports_whether_candidates_narrowed() {
    let _iso = hermetic::isolate();
    // `false` is the fallback case: the allowlist shared no files with the index, so
    // the search ran unfiltered and the document must say so.
    let products = SearchProducts {
        candidates_applied: Some(false),
        ..search_products()
    };
    let doc = render::search_json_value(&products, None);
    assert_doc_keys(&doc, &["query", "results", "timing", "candidates_applied"]);
    assert_eq!(doc["candidates_applied"], false);

    let applied = SearchProducts {
        candidates_applied: Some(true),
        ..search_products()
    };
    let doc = render::search_json_value(&applied, None);
    assert_eq!(doc["candidates_applied"], true);
}

#[test]
fn search_document_results_sorted_by_score_desc() {
    let _iso = hermetic::isolate();
    // Invariant the CLI scripts rely on: `jq '.results[0]'` is the best hit.
    let doc = render::search_json_value(&search_products(), None);
    let scores: Vec<f64> = doc["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["score"].as_f64().unwrap())
        .collect();
    assert!(
        scores.windows(2).all(|w| w[0] >= w[1]),
        "results must be sorted by score desc, got {scores:?}"
    );
}

// ---------------------------------------------------------------------------
// index
// ---------------------------------------------------------------------------

#[test]
fn stats_document_pins_key_sets() {
    let _iso = hermetic::isolate();
    let doc = render::stats_json_value(&stats_products()).unwrap();
    assert_doc_keys(&doc, &["index"]);
    assert_keys(
        &doc["index"],
        &[
            "database_path",
            "model",
            "chunks",
            "files",
            "indexed",
            "dimensions",
            "bytes",
        ],
    );
}

#[test]
fn index_document_pins_key_sets() {
    let _iso = hermetic::isolate();
    let doc = render::index_json_value(&index_products()).unwrap();
    assert_doc_keys(
        &doc,
        &[
            "database_path",
            "model",
            "dimensions",
            "dry_run",
            "incremental",
            "files_discovered",
            "files_indexed",
            "files_unchanged",
            "files_deleted",
            "chunks_created",
            "chunks_in_store",
            "fts_documents",
            "store_bytes",
        ],
    );
}

#[test]
fn index_document_includes_chunks_enriched_when_set() {
    let _iso = hermetic::isolate();
    let products = IndexProducts {
        chunks_enriched: Some(4),
        ..index_products()
    };
    let doc = render::index_json_value(&products).unwrap();
    assert_doc_keys(
        &doc,
        &[
            "database_path",
            "model",
            "dimensions",
            "dry_run",
            "incremental",
            "files_discovered",
            "files_indexed",
            "files_unchanged",
            "files_deleted",
            "chunks_created",
            "chunks_in_store",
            "fts_documents",
            "store_bytes",
            "chunks_enriched",
        ],
    );
    assert_eq!(doc["chunks_enriched"], 4);
}

// ---------------------------------------------------------------------------
// report
// ---------------------------------------------------------------------------

#[test]
fn report_document_pins_key_sets_without_index() {
    let _iso = hermetic::isolate();
    let doc = report_doc(&summary(), None);
    assert_doc_keys(&doc, &["summary", "index", "config"]);
    assert!(
        doc["index"].is_null(),
        "index is null when no DB exists for the repo"
    );

    let s = &doc["summary"];
    assert_keys(
        s,
        &[
            "repository",
            "total_files",
            "total_bytes",
            "languages",
            "frameworks",
        ],
    );
    assert_keys(
        &s["languages"][0],
        &["language", "file_count", "total_bytes"],
    );
}

#[test]
fn report_document_pins_key_sets_with_index() {
    let _iso = hermetic::isolate();
    let doc = report_doc(&summary(), Some(&stats_products()));
    assert_doc_keys(&doc, &["summary", "index", "config"]);

    let idx = &doc["index"];
    assert_keys(
        idx,
        &[
            "database_path",
            "model",
            "chunks",
            "files",
            "indexed",
            "dimensions",
            "bytes",
        ],
    );
}

#[test]
fn report_config_section_pins_the_config_show_key_set() {
    let _iso = hermetic::isolate();
    let doc = report_doc(&summary(), None);
    // The report's `config` section is the `config show` document minus its
    // `schema_version` stamp; both key sets must stay in lockstep.
    assert_keys(
        &doc["config"],
        &[
            "config_file",
            "config_schema_version",
            "scanner",
            "index",
            "search",
            "env",
        ],
    );
    // Same keys as the standalone document, minus its `schema_version` stamp.
    let standalone = render::config_show_json_value(&default_config(), None, &no_env());
    for key in doc["config"].as_object().unwrap().keys() {
        assert_eq!(doc["config"][key], standalone[key], "key {key} diverged");
    }
    assert!(
        doc["config"].get("schema_version").is_none(),
        "the report stamps schema_version once, at the document root"
    );
}

#[test]
fn report_config_section_is_never_null_and_reports_sources() {
    let _iso = hermetic::isolate();
    let doc = report_doc(&summary(), None);
    assert!(
        doc["config"].is_object(),
        "config section is an object, never null"
    );
    assert!(
        doc["config"]["config_file"].is_null(),
        "no fila.toml means null config_file"
    );
    for section in ["scanner", "index", "search"] {
        for (key, leaf) in doc["config"][section].as_object().unwrap() {
            if key == "exclusions" {
                continue;
            }
            assert_keys(leaf, &["value", "source"]);
            assert_eq!(leaf["source"], serde_json::json!("default"));
        }
    }

    let with_file = render::report_json_value(
        &summary(),
        None,
        &default_config(),
        Some(std::path::Path::new("/repo/fila.toml")),
        &no_env(),
    )
    .unwrap();
    assert_eq!(
        with_file["config"]["config_file"],
        serde_json::json!("/repo/fila.toml")
    );
    assert_eq!(
        with_file["config"]["scanner"]["follow_symlinks"]["source"],
        serde_json::json!("config")
    );
}

#[test]
fn report_summary_carries_architecture_when_present() {
    let _iso = hermetic::isolate();
    let s = AnalysisSummary {
        architecture: Some(fila_cli::grahm::ArchitectureSummary {
            symbols: 10,
            graph_nodes: 12,
            graph_edges: 20,
        }),
        ..summary()
    };
    let doc = report_doc(&s, None);
    assert_keys(
        &doc["summary"]["architecture"],
        &["symbols", "graph_nodes", "graph_edges"],
    );
}

#[test]
fn report_summary_omits_absent_architecture() {
    let _iso = hermetic::isolate();
    // `architecture: None` is skipped, not nulled; the pinned key set differs.
    let doc = report_doc(&summary(), None);
    assert_keys(
        &doc["summary"],
        &[
            "repository",
            "total_files",
            "total_bytes",
            "languages",
            "frameworks",
        ],
    );
}

// ---------------------------------------------------------------------------
// search --blast
// ---------------------------------------------------------------------------

#[test]
fn search_blast_document_appends_the_traversal_sections() {
    let _iso = hermetic::isolate();
    let doc = render::search_json_value(&search_products(), Some(&trace_products()));
    assert_doc_keys(
        &doc,
        &[
            "query",
            "results",
            "timing",
            "seeds",
            "required_by",
            "depends_on",
        ],
    );

    assert_keys(
        &doc["seeds"][0],
        &[
            "origin",
            "label",
            "node_id",
            "name",
            "kind",
            "direct_dependents",
            "total_impacted",
        ],
    );
    let node_keys = &["node_id", "name", "kind", "path", "depth", "via"];
    assert_keys(&doc["seeds"][0]["direct_dependents"][0], node_keys);
    assert_keys(&doc["required_by"][0], node_keys);
    assert_keys(&doc["depends_on"][0], node_keys);
    assert_keys(&doc["required_by"][0]["via"][0], &["kind", "depth"]);

    // The search half of the document is untouched by the traversal.
    assert_eq!(doc["query"], "header component");
    assert_eq!(doc["results"].as_array().unwrap().len(), 2);
}

#[test]
fn search_blast_has_no_via_filter_key() {
    let _iso = hermetic::isolate();
    // `--via` is a traversal filter, not a document field: the JSON schema must be
    // identical with and without it, so no `via`/`kinds`-style key may appear at
    // any level. The renderer takes no filter argument for the document at all,
    // which is the structural guarantee; this pins it against accidental addition.
    let doc = render::search_json_value(&search_products(), Some(&trace_products()));
    assert_no_key(&doc, &["via_kinds", "kinds", "filter"]);
    // The only `via` allowed anywhere is the pinned per-node incoming-kind list.
    assert_keys(
        &doc["required_by"][0],
        &["node_id", "name", "kind", "path", "depth", "via"],
    );
}

#[test]
fn graph_only_document_has_the_same_key_set_as_blast() {
    let _iso = hermetic::isolate();
    // `--graph-only` emits the `--blast` document with an empty retrieval half:
    // `results` is an empty array and `timing` null, every other key identical.
    let blast = render::search_json_value(&search_products(), Some(&trace_products()));
    let graph_products = SearchProducts {
        query: "header component".into(),
        results: Vec::new(),
        timings: None,
        candidates_applied: None,
    };
    let graph_only = render::search_json_value(&graph_products, Some(&trace_products()));

    // Same top-level key set, including schema_version, in the same order.
    assert_eq!(graph_only.object_key_set(), blast.object_key_set());
    let blast_rest: Vec<String> = blast.object_key_set()[1..].to_vec();
    let graph_rest: Vec<String> = graph_only.object_key_set()[1..].to_vec();
    assert_eq!(graph_rest, blast_rest, "top-level keys diverged");

    // The traversal sections are byte-identical; only the retrieval half differs.
    for key in ["seeds", "required_by", "depends_on"] {
        assert_eq!(graph_only[key], blast[key], "{key} section diverged");
    }
    assert_eq!(graph_only["query"], blast["query"]);
    assert_eq!(graph_only["results"], serde_json::json!([]));
    assert!(graph_only["timing"].is_null());
}

#[test]
fn search_text_header_is_single_line_with_query_and_count() {
    let _iso = hermetic::isolate();
    let products = search_products();
    let text = render::search_text_value(&products, false, false, false, None, None);
    let first = text.lines().next().unwrap_or_default();
    assert_eq!(first, "\"header component\" (2 results) :");
    assert!(
        !text.contains("Query:"),
        "query rides on the header line: {text}"
    );
    assert!(
        !text.contains("Found "),
        "count rides on the header line: {text}"
    );
}

#[test]
fn search_blast_text_header_always_shows_active_via_kinds() {
    let _iso = hermetic::isolate();
    let products = search_products();
    let blast = trace_products();

    // No filter: the header must still state the default kinds the traversal follows.
    let default = render::search_text_value(&products, false, false, false, Some(&blast), None);
    assert!(
        default.contains("Via: imports,calls,routes_to,inherits_from,depends_on"),
        "default header must list the default traversal kinds: {default}"
    );

    // Explicit filter: the header reflects exactly what was selected, in parse order.
    let via: std::collections::HashSet<grahm::graph::EdgeKind> = [
        grahm::graph::EdgeKind::Calls,
        grahm::graph::EdgeKind::Imports,
    ]
    .into_iter()
    .collect();
    let filtered =
        render::search_text_value(&products, false, false, false, Some(&blast), Some(&via));
    assert!(
        filtered.contains("Via: imports,calls"),
        "filtered header must list the selected kinds: {filtered}"
    );
    assert!(
        !filtered.contains("routes_to"),
        "unselected kinds must not appear in the header: {filtered}"
    );
}

#[test]
fn search_blast_text_nodes_carry_their_via_kinds() {
    let _iso = hermetic::isolate();
    let products = search_products();
    let blast = trace_products();
    let text = render::search_text_value(&products, false, false, false, Some(&blast), None);
    // The fixture node carries one `calls` edge at depth 1; both sections must
    // render a flat table row carrying kind, depth, name, and path columns.
    let rows: Vec<_> = text
        .lines()
        .filter(|l| l.contains("App [src/App.tsx]"))
        .collect();
    assert_eq!(
        rows.len(),
        2,
        "required_by and depends_on entries must each show the row: {text}"
    );
    for line in &rows {
        // Padded to uniform width: kind and depth occupy their columns.
        assert!(
            line.starts_with("  calls ") && line.contains(" 1     App "),
            "row must carry kind and depth columns: {line}"
        );
    }
}

#[test]
fn search_blast_text_section_uses_flat_uniform_table() {
    let _iso = hermetic::isolate();
    // Seed-like node: no via kinds -> blank kind and depth columns.
    let seed_node = ImpactedNode {
        node_id: "sym:s0".into(),
        name: "stats".into(),
        kind: "function".into(),
        path: Some("dgrep/src/fts/tantivy_store.rs".into()),
        depth: 0,
        via: vec![],
    };
    let mut blast = trace_products();
    blast.required_by.insert(0, seed_node);
    let text =
        render::search_text_value(&search_products(), false, false, false, Some(&blast), None);

    // No box-drawing characters or the old `depth:` word anywhere.
    assert!(
        !text.contains('┌') && !text.contains('├') && !text.contains("depth:"),
        "output must be a flat table with no box drawing or 'depth:': {text}"
    );
    // Column header row and combined section header (columns padded to width).
    let header_row = text
        .lines()
        .find(|l| l.contains("name [path]"))
        .expect("column header row");
    assert!(
        header_row == "  kind   depth name [path]",
        "unexpected column header: {header_row:?}"
    );
    assert!(
        text.contains("Required by (2 nodes) :"),
        "missing section header: {text}"
    );
    // Depth-0 node: kind and depth columns blank.
    let blank_row = text
        .lines()
        .find(|l| l.contains("stats [dgrep/src/fts/tantivy_store.rs]"))
        .expect("depth-0 node row");
    assert!(
        blank_row == "               stats [dgrep/src/fts/tantivy_store.rs]",
        "depth-0 node must have blank kind/depth columns: {blank_row:?}"
    );
}

#[test]
fn search_text_omits_blast_sections_without_the_flag() {
    let _iso = hermetic::isolate();
    let text = render::search_text_value(&search_products(), false, false, false, None, None);
    for section in ["Via:", "Seeds:", "Required by", "Depends on"] {
        assert!(
            !text.contains(section),
            "'{section}' must not appear without --blast: {text}"
        );
    }
}

/// Recursively assert no object anywhere in `value` carries one of `forbidden`.
fn assert_no_key(value: &serde_json::Value, forbidden: &[&str]) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                assert!(
                    !forbidden.contains(&key.as_str()),
                    "unexpected key '{key}' in trace document: {value}"
                );
                assert_no_key(child, forbidden);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                assert_no_key(item, forbidden);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// One document per invocation (single line, single JSON value)
// ---------------------------------------------------------------------------

fn assert_single_line_document(doc: &serde_json::Value) {
    let serialized = doc.to_string();
    assert!(
        !serialized.contains('\n'),
        "document must serialize to a single line"
    );
}

#[test]
fn every_document_is_one_line_one_document() {
    let iso = hermetic::isolate();
    assert_single_line_document(&render::search_json_value(&search_products(), None));
    assert_single_line_document(&render::index_json_value(&index_products()).unwrap());
    assert_single_line_document(&report_doc(&summary(), None));
    assert_single_line_document(&render::search_json_value(
        &search_products(),
        Some(&trace_products()),
    ));
    assert_single_line_document(&render::model_list_json_value(
        std::path::Path::new("/cache"),
        false,
        &[],
    ));
    assert_single_line_document(&render::model_download_json_value(
        "m",
        std::path::Path::new("/cache"),
        10,
    ));
    assert_single_line_document(&render::config_show_json_value(
        &default_config(),
        None,
        &fila_cli::config::EnvSources::from_environment(iso.paths()),
    ));
}

// ---------------------------------------------------------------------------
// model list / model download (land with Stage 3.3)
// ---------------------------------------------------------------------------

#[test]
fn model_list_document_pins_key_sets() {
    let iso = hermetic::isolate();
    let entries = fila_cli::model::list(iso.paths()).unwrap();
    let doc = render::model_list_json_value(std::path::Path::new("/cache"), false, &entries);
    assert_doc_keys(&doc, &["cache_dir", "offline", "models"]);

    // All 19 managed models (18 embedding + the reranker), per-object key set pinned.
    assert_eq!(doc["models"].as_array().unwrap().len(), 19);
    let model_keys = &[
        "name",
        "repo",
        "kind",
        "dimensions",
        "quantized",
        "cached",
        "bytes",
    ];
    for model in doc["models"].as_array().unwrap() {
        assert_keys(model, model_keys);
        assert!(model["kind"] == "embedding" || model["kind"] == "reranker");
    }
}

#[test]
fn model_download_document_pins_key_sets() {
    let _iso = hermetic::isolate();
    let doc = render::model_download_json_value("minilm-l6-q", std::path::Path::new("/cache"), 42);
    assert_doc_keys(&doc, &["model", "cache_dir", "bytes"]);
    assert_eq!(doc["model"], serde_json::json!("minilm-l6-q"));
    assert_eq!(doc["bytes"], serde_json::json!(42));
}

#[test]
fn model_locate_document_pins_key_sets() {
    let _iso = hermetic::isolate();
    let doc = render::model_locate_json_value(std::path::Path::new("/cache"));
    assert_doc_keys(&doc, &["cache_dir"]);
    assert_eq!(doc["cache_dir"], serde_json::json!("/cache"));
}

// ---------------------------------------------------------------------------
// config show (fila.toml)
// ---------------------------------------------------------------------------

fn default_config() -> fila_cli::config::FilaConfig {
    fila_cli::config::FilaConfig::default()
}

/// Env snapshot with no tracked vars set: tests that assert on `default` /
/// `config` sources must not be polluted by the ambient environment.
fn no_env() -> fila_cli::config::EnvSources {
    fila_cli::config::EnvSources {
        active: false,
        vars: Vec::new(),
        state_root: std::path::PathBuf::from("/state"),
        model_cache: std::path::PathBuf::from("/cache"),
    }
}

#[test]
fn config_show_document_pins_key_sets() {
    let _iso = hermetic::isolate();
    let doc = render::config_show_json_value(&default_config(), None, &no_env());
    assert_doc_keys(
        &doc,
        &[
            "config_file",
            "config_schema_version",
            "scanner",
            "index",
            "search",
            "env",
        ],
    );
    assert!(
        doc["config_file"].is_null(),
        "no fila.toml means null config_file"
    );

    // Every leaf key carries exactly value + source.
    let leaf_keys = &["value", "source"];
    for section in ["scanner", "index", "search"] {
        assert!(doc[section].is_object(), "{section} must be an object");
    }
    assert_keys(&doc["config_schema_version"], leaf_keys);
    for leaf in doc["scanner"]["exclusions"].as_object().unwrap().values() {
        assert_keys(leaf, leaf_keys);
    }
    for section in ["scanner", "index", "search"] {
        for (key, leaf) in doc[section].as_object().unwrap() {
            if key == "exclusions" {
                continue;
            }
            assert_keys(leaf, leaf_keys);
        }
    }

    // Default config: every source is "default" and config_file is null.
    assert_eq!(
        doc["config_schema_version"]["source"],
        serde_json::json!("default")
    );
    assert_eq!(doc["index"]["model"]["value"], serde_json::Value::Null);
    assert_eq!(doc["search"]["max_results"]["value"], serde_json::json!(25));
}

#[test]
fn config_show_with_file_labels_sources_config() {
    let _iso = hermetic::isolate();
    let doc = render::config_show_json_value(
        &default_config(),
        Some(std::path::Path::new("/repo/fila.toml")),
        &no_env(),
    );
    assert_eq!(doc["config_file"], serde_json::json!("/repo/fila.toml"));
    assert_eq!(
        doc["scanner"]["follow_symlinks"]["source"],
        serde_json::json!("config")
    );
}

#[test]
fn config_show_env_source_wins_over_config() {
    let _iso = hermetic::isolate();
    let env = fila_cli::config::EnvSources {
        active: true,
        vars: vec![("FILAMENT_HOME".into(), "/custom/home".into())],
        state_root: std::path::PathBuf::from("/custom/home"),
        model_cache: std::path::PathBuf::from("/cache"),
    };
    let doc = render::config_show_json_value(
        &default_config(),
        Some(std::path::Path::new("/repo/fila.toml")),
        &env,
    );
    assert_eq!(
        doc["scanner"]["follow_symlinks"]["source"],
        serde_json::json!("env"),
        "env vars override even a present fila.toml"
    );
    assert_eq!(doc["env"]["active"], serde_json::json!(true));
    assert_eq!(
        doc["env"]["vars"],
        serde_json::json!([{"name": "FILAMENT_HOME", "value": "/custom/home"}])
    );
    assert_eq!(doc["env"]["state_root"], serde_json::json!("/custom/home"));
    assert_eq!(doc["env"]["model_cache"], serde_json::json!("/cache"));
}
