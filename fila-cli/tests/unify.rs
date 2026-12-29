// SPDX-License-Identifier: blessing
//! Stage 2 tests: the location↔symbol mapping and graph joins must be trusted
//! before any join output is used.
//!
//! All tests are hermetic (grahm fixtures only); the dgrep index/search paths
//! stay behind `--features ml` in `library.rs`. Each runs inside `hermetic::isolate()`
//! (Stage 3.2), which also asserts the real `~/.dgrep` stays untouched.

mod hermetic;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use fila_cli::unify::{self, Location};
use grahm::graph::EdgeKind;

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("grahm")
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// A synthetic dgrep-style hit: 0-based, end-exclusive lines.
fn hit(path: &str, start_line: usize, end_line: usize) -> dgrep::SearchResult {
    dgrep::SearchResult {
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

/// Load a fixture's join; the caller must hold a `hermetic::isolate()` guard.
async fn joined(fixture: &str) -> unify::JoinedIndex {
    unify::JoinedIndex::load(&fixture_dir(fixture))
        .await
        .unwrap_or_else(|e| panic!("failed to load join for {fixture}: {e:#}"))
}

// ---------------------------------------------------------------------------
// 2.1 location ↔ symbol mapping
// ---------------------------------------------------------------------------

#[tokio::test]
async fn maps_chunk_lines_onto_symbols_in_rust_fixture() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;

    // worker/src/processor.rs: `pub fn process_batch()` is on 1-based line 2.
    // dgrep would report it as 0-based start 1, end 4 (exclusive).
    let sym = joined
        .symbol_at("worker/src/processor.rs", 2)
        .expect("process_batch span");
    assert_eq!(sym.name, "process_batch");
    assert_eq!(sym.kind, grahm::symbols::SymbolKind::Function);

    // worker/src/main.rs: `pub fn main()` on 1-based line 3.
    let sym = joined
        .symbol_at("worker/src/main.rs", 3)
        .expect("main span");
    assert_eq!(sym.name, "main");
}

#[tokio::test]
async fn maps_chunk_lines_onto_symbols_in_python_fixture() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;

    // api/app.py: `def health_check():` on 1-based line 7.
    let sym = joined
        .symbol_at("api/app.py", 7)
        .expect("health_check span");
    assert_eq!(sym.name, "health_check");

    // api/models.py: `class AuditLog(Base):` on 1-based line 6.
    let sym = joined.symbol_at("api/models.py", 6).expect("AuditLog span");
    assert_eq!(sym.name, "AuditLog");
}

#[tokio::test]
async fn hit_location_conversion_is_1_based_inclusive() {
    let _iso = hermetic::isolate();
    // A chunk covering 0-based lines [6, 8) is 1-based lines 7..=8.
    let r = hit("api/app.py", 6, 8);
    let loc = Location::from_search_result(&r);
    assert_eq!(loc.path, "api/app.py");
    assert_eq!((loc.start_line, loc.end_line), (7, 8));

    // The joined symbol for that range must be health_check (line 7).
    let joined = joined("fixture_d_mixed").await;
    let sym = joined
        .symbol_at(&loc.path, loc.start_line)
        .expect("hit maps to a symbol");
    assert_eq!(sym.name, "health_check");
}

#[tokio::test]
async fn path_normalization_survives_both_sides() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    // Same file spelled three ways must resolve identically.
    for path in ["api/app.py", "./api/app.py", "api\\app.py"] {
        let sym = joined
            .symbol_at(path, 7)
            .unwrap_or_else(|| panic!("no symbol for {path}"));
        assert_eq!(sym.name, "health_check");
    }
}

#[tokio::test]
async fn lines_outside_any_symbol_map_to_nothing() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    // api/app.py has content on line 1 (an import) with no symbol there.
    assert!(joined.symbol_at("api/app.py", 1).is_none());
    // A file the graph never parsed.
    assert!(joined.symbol_at("nope/missing.rs", 3).is_none());
}

#[tokio::test]
async fn innermost_symbol_wins_for_nested_spans() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    // api/models.py: `class AuditLog` (line 6) contains attribute assignments;
    // a line inside the class body that is also within the class span resolves
    // to the class (no smaller nested symbol exists in this fixture).
    let sym = joined
        .symbol_at("api/models.py", 7)
        .expect("inside AuditLog");
    assert_eq!(sym.name, "AuditLog");
}

// ---------------------------------------------------------------------------
// 2.2 graph-guided expansion
// ---------------------------------------------------------------------------

#[tokio::test]
async fn expand_hit_attaches_symbol_and_file_context() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    let r = hit("api/app.py", 6, 8); // health_check
    let expanded = joined.expand_hit(&r);

    let ctx = expanded
        .context
        .expect("health_check should have graph context");
    assert_eq!(ctx.symbol.name, "health_check");
    assert_eq!(ctx.location.start_line, 7);
    // The file node exists and carries the hit's path.
    let file = ctx.file.expect("file node");
    assert_eq!(file.path, "api/app.py");
}

#[tokio::test]
async fn expand_hit_without_graph_context_is_none() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    let r = hit("api/app.py", 0, 1); // the import line: no symbol
    let expanded = joined.expand_hit(&r);
    assert!(expanded.context.is_none());
    // The hit itself is still present.
    assert_eq!(expanded.result.path, "api/app.py");
}

#[tokio::test]
async fn expansion_finds_callers_via_calls_edges() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    // ts_service: fnA (a.ts) calls fnB (b.ts) and vice versa (fixture's
    // intentional circular pair). The heuristic Calls edges must connect them.
    let r = hit("ts_service/src/b.ts", 2, 4); // fnB, 0-based [2,4) -> line 3
    let expanded = joined.expand_hit(&r);
    let ctx = expanded.context.expect("fnB context");
    assert_eq!(ctx.symbol.name, "fnB");

    let caller_names: Vec<_> = ctx.callers.iter().map(|n| n.name.as_str()).collect();
    let callee_names: Vec<_> = ctx.callees.iter().map(|n| n.name.as_str()).collect();
    assert!(
        caller_names.contains(&"fnA") || callee_names.contains(&"fnA"),
        "expected fnA↔fnB edge, callers={caller_names:?} callees={callee_names:?}"
    );
}

#[tokio::test]
async fn expansion_lists_file_siblings() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    // worker/src/main.rs declares `main`; processor.rs declares `process_batch`.
    // Siblings of `main` are other symbols in the same file (none here), so the
    // check is structural: the call must not error and relations must be tagged.
    let r = hit("worker/src/main.rs", 2, 4); // main, 0-based [2,4)
    let expanded = joined.expand_hit(&r);
    let ctx = expanded.context.expect("main context");
    assert_eq!(ctx.symbol.name, "main");
    for sibling in &ctx.siblings {
        assert_eq!(sibling.relation, "sibling");
    }
}

// ---------------------------------------------------------------------------
// 2.3 search-seeded traversal
// ---------------------------------------------------------------------------

#[tokio::test]
async fn trace_from_results_seeds_and_traverses() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    // Synthetic hit on process_batch (0-based [1, 4)).
    let results = vec![hit("worker/src/processor.rs", 1, 4)];

    let products =
        unify::trace_from_results(&repo, "batch processing", &results, None, false, None)
            .await
            .expect("trace should succeed");

    assert_eq!(products.seeds.len(), 1);
    let seed = &products.seeds[0];
    assert_eq!(seed.origin, "search");
    assert_eq!(seed.name, "process_batch");
    assert!(seed.node_id.starts_with("sym:"));

    // worker/src/main.rs calls process_batch(), so the blast radius must
    // include at least one dependent.
    assert!(
        seed.total_impacted >= 1,
        "expected dependents of process_batch, got {}",
        seed.total_impacted
    );
    assert!(!products.required_by.is_empty());
}

#[tokio::test]
async fn trace_entries_carry_via_edge_kinds() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let results = vec![hit("worker/src/processor.rs", 1, 4)];
    let products =
        unify::trace_from_results(&repo, "batch processing", &results, None, false, None)
            .await
            .expect("trace should succeed");

    let known = [
        "calls",
        "imports",
        "inherits_from",
        "routes_to",
        "depends_on",
    ];

    // required_by: process_batch is reached by a Calls edge from main.
    let entry = products
        .required_by
        .iter()
        .find(|n| n.node_id == seed_node_id(&products, "process_batch"))
        .expect("process_batch in required_by");
    assert!(
        entry.via.is_empty(),
        "seed itself carries no via: {:?}",
        entry.via
    );

    for node in &products.required_by {
        if node.node_id == seed_node_id(&products, "process_batch") {
            continue;
        }
        // Nodes reached via Contains-only paths (e.g. file nodes containing a
        // route, api_route nodes reached via their file's Contains edge)
        // legitimately carry no non-containment incoming kind.
        if node.via.is_empty() && (node.kind == "file" || node.kind == "api_route") {
            continue;
        }
        assert!(
            node.via
                .iter()
                .any(|e| known.contains(&e.kind.as_str()) && e.depth >= 1),
            "required_by {} (kind {}) has unexpected via {:?}",
            node.node_id,
            node.kind,
            node.via
        );
    }

    // depends_on: process_batch has no outgoing edges in this fixture, so it
    // must be empty; tag a richer fixture to exercise outgoing traversal.
    assert!(
        products.depends_on.is_empty(),
        "unexpected depends_on: {:?}",
        products.depends_on
    );

    // fnA calls fnB and imports typeorm; both targets must carry via kinds.
    let repo_ts = fixture_dir("fixture_d_mixed");
    let results_a = vec![hit("ts_service/src/a.ts", 2, 5)]; // 0-based fnA
    let ts_products = unify::trace_from_results(&repo_ts, "fnA", &results_a, None, false, None)
        .await
        .expect("ts trace should succeed");
    assert!(
        !ts_products.depends_on.is_empty(),
        "expected fnA's dependencies in depends_on"
    );
    for node in &ts_products.depends_on {
        assert!(
            node.via
                .iter()
                .any(|e| known.contains(&e.kind.as_str()) && e.depth >= 1),
            "depends_on {} has unexpected via {:?}",
            node.node_id,
            node.via
        );
    }
}

fn seed_node_id(products: &unify::TraceProducts, name: &str) -> String {
    products
        .seeds
        .iter()
        .find(|s| s.name == name)
        .expect("seed")
        .node_id
        .clone()
}

#[tokio::test]
async fn trace_depth_limits_traversal() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let results = vec![hit("worker/src/processor.rs", 1, 4)];

    let shallow = unify::trace_from_results(&repo, "q", &results, Some(0), false, None)
        .await
        .unwrap();
    let deep = unify::trace_from_results(&repo, "q", &results, None, false, None)
        .await
        .unwrap();

    // depth 0 still reports the seed but traverses nothing; the unbounded
    // closure may be larger.
    assert_eq!(shallow.seeds.len(), 1);
    assert!(shallow.depends_on.is_empty());
    assert!(shallow.required_by.iter().all(|n| n.depth == 0));
    assert!(deep.seeds.len() >= shallow.seeds.len());
}

#[tokio::test]
async fn trace_without_seeds_is_empty_not_an_error() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let results = vec![hit("broken/syntax_error.rs", 0, 2)]; // unparsed file

    let products = unify::trace_from_results(&repo, "q", &results, None, false, None)
        .await
        .unwrap();
    assert!(products.seeds.is_empty());
    assert!(products.required_by.is_empty());
}

#[tokio::test]
async fn trace_seeds_when_hit_paths_are_absolute() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    // dgrep chunk paths are absolute; the join must resolve them against the repo.
    let abs = repo.join("worker/src/processor.rs");
    let results = vec![hit(&abs.to_string_lossy(), 1, 4)];

    let products =
        unify::trace_from_results(&repo, "batch processing", &results, None, false, None)
            .await
            .expect("trace should succeed");

    assert_eq!(products.seeds.len(), 1);
    assert_eq!(products.seeds[0].name, "process_batch");
}

// ---------------------------------------------------------------------------
// `--via` edge-kind filter (traversal allowlist)
// ---------------------------------------------------------------------------

/// The seed of a fixture trace keyed by name; panics if absent.
fn seed_id<'a>(products: &'a unify::TraceProducts, name: &str) -> &'a str {
    &products
        .seeds
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no seed named {name}"))
        .node_id
}

/// The `via` kinds on `required_by` entries other than the seed itself.
fn non_seed_via(products: &unify::TraceProducts) -> Vec<Vec<unify::ViaEdge>> {
    let seed = seed_id(products, "process_batch");
    products
        .required_by
        .iter()
        .filter(|n| n.node_id != seed)
        .map(|n| n.via.clone())
        .collect()
}

/// `via` allowlist of the given kinds.
fn via(kinds: &[EdgeKind]) -> Option<HashSet<EdgeKind>> {
    Some(kinds.iter().copied().collect())
}

#[tokio::test]
async fn via_imports_drops_calls_only_dependents_from_required_by() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let results = vec![hit("worker/src/processor.rs", 1, 4)];

    // Default: worker/src/main.rs (`main`) reaches process_batch by a Calls edge,
    // and the heuristic Calls closure drags in the gateway's circular pair.
    let default = unify::trace_from_results(&repo, "q", &results, None, false, None)
        .await
        .unwrap();
    let default_via: Vec<String> = non_seed_via(&default)
        .into_iter()
        .flatten()
        .map(|e| e.kind)
        .collect();
    assert!(
        default_via.iter().any(|k| k == "calls"),
        "unfiltered trace must follow calls edges: {default_via:?}"
    );

    // imports-only: the fixture's only incoming edges into process_batch are a
    // Calls edge (from `main`) and a Contains edge (from its file), so the
    // Calls-only dependents must drop out entirely.
    let filtered =
        unify::trace_from_results(&repo, "q", &results, None, false, via(&[EdgeKind::Imports]))
            .await
            .unwrap();

    assert_eq!(
        filtered.required_by.len(),
        1,
        "only the seed may remain: {:?}",
        filtered.required_by
    );
    assert_eq!(
        filtered.required_by[0].node_id,
        seed_id(&default, "process_batch")
    );
    assert_eq!(filtered.seeds[0].total_impacted, 0);
}

#[tokio::test]
async fn default_via_keeps_dependents_the_imports_filter_drops() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let results = vec![hit("worker/src/processor.rs", 1, 4)];

    // Regression guard: `via: None` must stay a strict superset of the
    // imports-only traversal (default behavior unchanged when the flag is absent).
    let default = unify::trace_from_results(&repo, "q", &results, None, false, None)
        .await
        .unwrap();
    let filtered =
        unify::trace_from_results(&repo, "q", &results, None, false, via(&[EdgeKind::Imports]))
            .await
            .unwrap();

    let default_ids: HashSet<&str> = default
        .required_by
        .iter()
        .map(|n| n.node_id.as_str())
        .collect();
    for node in &filtered.required_by {
        assert!(
            default_ids.contains(node.node_id.as_str()),
            "filtered node {} missing from the default closure",
            node.node_id
        );
    }
    assert!(
        default.required_by.len() > filtered.required_by.len(),
        "the default closure must be strictly larger on this fixture"
    );
}

#[tokio::test]
async fn via_filter_applies_to_depends_on_traversal() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    // fnA (ts_service/src/a.ts) calls fnB; the two files also import each other.
    let results = vec![hit("ts_service/src/a.ts", 2, 5)];

    let default = unify::trace_from_results(&repo, "q", &results, None, false, None)
        .await
        .unwrap();
    assert!(
        !default.depends_on.is_empty(),
        "fnA must have depends_on entries by default"
    );

    // fnA has no outgoing Imports edges in this fixture (only Calls), so an
    // imports-only traversal must yield nothing.
    let filtered =
        unify::trace_from_results(&repo, "q", &results, None, false, via(&[EdgeKind::Imports]))
            .await
            .unwrap();
    assert!(
        filtered.depends_on.is_empty(),
        "imports-only must not follow calls edges: {:?}",
        filtered.depends_on
    );
    // The filter is a traversal filter: seeds are unaffected.
    assert_eq!(filtered.seeds.len(), default.seeds.len());
}

// ---------------------------------------------------------------------------
// 2.4 enriched indexing
// ---------------------------------------------------------------------------

#[tokio::test]
async fn enrichment_attaches_symbol_context_to_chunks() {
    use dgrep::chunker::SemanticChunker;
    use dgrep::Language;

    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let joined = joined("fixture_d_mixed").await;

    let source = std::fs::read_to_string(repo.join("api/app.py")).unwrap();
    let mut chunker = SemanticChunker::new(100, 2000, 10);
    let mut chunks = chunker
        .chunk_semantic(Language::Python, Path::new("api/app.py"), &source)
        .unwrap();
    assert!(!chunks.is_empty());

    let before: Vec<Vec<String>> = chunks.iter().map(|c| c.context.clone()).collect();
    let stats = unify::enrich_chunks(&mut chunks, &joined);
    assert!(stats.enriched > 0, "at least one chunk should enrich");

    // Enriched chunks carry symbol/graph breadcrumbs; unenriched ones do not.
    let enriched_contexts: Vec<_> = chunks
        .iter()
        .zip(&before)
        .filter(|(c, b)| c.context.len() > b.len())
        .map(|(c, _)| c.context.clone())
        .collect();
    assert!(!enriched_contexts.is_empty());
    let joined_ctx: Vec<String> = enriched_contexts.iter().flatten().cloned().collect();
    assert!(
        joined_ctx.iter().any(|c| c.starts_with("Symbol: ")),
        "expected Symbol breadcrumbs, got {joined_ctx:?}"
    );
    assert!(
        joined_ctx.iter().any(|c| c.starts_with("Graph: ")),
        "expected Graph breadcrumbs, got {joined_ctx:?}"
    );
}

#[tokio::test]
async fn enrichment_is_idempotent_per_field() {
    use dgrep::chunker::SemanticChunker;
    use dgrep::Language;

    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let joined = joined("fixture_d_mixed").await;

    let source = std::fs::read_to_string(repo.join("api/app.py")).unwrap();
    let mut chunker = SemanticChunker::new(100, 2000, 10);
    let mut chunks = chunker
        .chunk_semantic(Language::Python, Path::new("api/app.py"), &source)
        .unwrap();

    unify::enrich_chunks(&mut chunks, &joined);
    let once: Vec<Vec<String>> = chunks.iter().map(|c| c.context.clone()).collect();
    unify::enrich_chunks(&mut chunks, &joined);
    let twice: Vec<Vec<String>> = chunks.iter().map(|c| c.context.clone()).collect();
    assert_eq!(
        once, twice,
        "second enrichment must not duplicate breadcrumbs"
    );
}
// ---------------------------------------------------------------------------
// JSON contract shape (Stage 3.1 will freeze this; pin the essentials now)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn expanded_hit_serializes_with_flat_result_and_context() {
    let _iso = hermetic::isolate();
    let joined = joined("fixture_d_mixed").await;
    let r = hit("api/app.py", 6, 8);
    let expanded = joined.expand_hit(&r);

    let value = serde_json::to_value(&expanded).unwrap();
    // Flattened hit fields are at the top level.
    assert_eq!(value["path"], "api/app.py");
    assert_eq!(value["start_line"], 6);
    assert_eq!(value["end_line"], 8);
    assert_eq!(value["score"], 0.5);
    // Graph context nests under `context`.
    let ctx = &value["context"];
    assert_eq!(ctx["symbol"]["name"], "health_check");
    assert_eq!(ctx["location"]["start_line"], 7);
    assert!(ctx["callees"].is_array());
    assert!(ctx["callers"].is_array());
    assert!(ctx["siblings"].is_array());
}

#[tokio::test]
async fn trace_products_serialize() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_d_mixed");
    let results = vec![hit("worker/src/processor.rs", 1, 4)];
    let products = unify::trace_from_results(&repo, "batch", &results, None, false, None)
        .await
        .unwrap();

    let value = serde_json::to_value(&products).unwrap();
    assert_eq!(value["query"], "batch");
    assert_eq!(value["seeds"][0]["name"], "process_batch");
    assert!(value["required_by"].is_array());
    assert!(value["depends_on"].is_array());
}
