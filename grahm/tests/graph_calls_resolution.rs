//! Integration test: the qualified calls-edge heuristic over the real fixture pipeline.
//!
//! Asserts `fixture_d_mixed` still produces its genuine Calls edges after replacing the
//! old whole-file substring scan (hub-prone) with scope-qualified matching:
//! - `main` (worker/src/main.rs) calls `processor::process_batch()` -> Calls edge.
//! - ts_service `fnA` <-> `fnB` mutual calls -> Calls edges (unambiguous bare names).

use std::path::Path;

use grahm::analysis::run_repository_analysis;
use grahm::architecture::ArchitectureEngine;
use grahm::config::GrahmConfig;
use grahm::graph::{EdgeKind, NodeKind};

const FIXTURE: &str = "tests/fixtures/fixture_d_mixed";

/// Find a symbol node id by bare name, optionally scoped to a file substring.
///
/// Node kinds differ per extractor (`Function` vs `Method` once a Rust file is scoped by
/// its module name), so the lookup matches any callable node kind and disambiguates by
/// file when names repeat across the fixture.
fn node_id_for_name(
    graph: &grahm::graph::ArchitectureGraph,
    name: &str,
    file_contains: &str,
) -> String {
    let matches = |n: &grahm::graph::GraphNode| {
        n.name == name
            && matches!(n.kind, NodeKind::Function | NodeKind::Method)
            && n.file_path
                .as_ref()
                .map(|p| p.to_string_lossy().contains(file_contains))
                .unwrap_or(false)
    };
    graph
        .nodes()
        .find(|n| matches(n))
        .unwrap_or_else(|| panic!("node {name:?} in {file_contains:?} not found"))
        .id
        .clone()
}

/// True when the graph has a Calls edge from `from_name` to any node named `to_name`.
fn has_calls_edge(
    graph: &grahm::graph::ArchitectureGraph,
    from_name: &str,
    from_file: &str,
    to_name: &str,
) -> bool {
    let from_id = node_id_for_name(graph, from_name, from_file);
    graph
        .outgoing_edges(&from_id)
        .iter()
        .any(|(target, edge)| edge.kind == EdgeKind::Calls && target.name == to_name)
}

#[test]
fn main_calls_process_batch_via_qualified_suffix() {
    let path = Path::new(FIXTURE);
    let stage1 = run_repository_analysis(path, GrahmConfig::default()).unwrap();
    let bundle = ArchitectureEngine::new().analyze(path, &stage1).unwrap();

    assert!(
        has_calls_edge(&bundle.graph, "main", "worker", "process_batch"),
        "main must keep its Calls edge to process_batch (source calls processor::process_batch())"
    );
}

#[test]
fn ts_service_fn_a_fn_b_mutual_calls_survive() {
    let path = Path::new(FIXTURE);
    let stage1 = run_repository_analysis(path, GrahmConfig::default()).unwrap();
    let bundle = ArchitectureEngine::new().analyze(path, &stage1).unwrap();

    // fnA/fnB are unique bare names in this fixture, so unqualified `fnB()` / `fnA()`
    // calls still resolve.
    let bare_names: Vec<&str> = bundle
        .symbol_index
        .iter()
        .filter(|s| s.name == "fnA" || s.name == "fnB")
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(bare_names.len(), 2, "expected exactly one fnA and one fnB");

    assert!(
        has_calls_edge(&bundle.graph, "fnA", "a.ts", "fnB"),
        "fnA must keep its Calls edge to fnB"
    );
    assert!(
        has_calls_edge(&bundle.graph, "fnB", "b.ts", "fnA"),
        "fnB must keep its Calls edge to fnA"
    );
}

#[test]
fn no_calls_edges_into_bare_new_hub() {
    // fixture_d_mixed has no `Path::new(` pattern (verified); assert no Calls edge points
    // at any symbol named `new` at all, guarding the hub regression on the real pipeline.
    let path = Path::new(FIXTURE);
    let stage1 = run_repository_analysis(path, GrahmConfig::default()).unwrap();
    let bundle = ArchitectureEngine::new().analyze(path, &stage1).unwrap();

    let has_new_symbol = bundle
        .symbol_index
        .iter()
        .any(|s| s.name == "new" && s.is_callable());
    if !has_new_symbol {
        return; // fixture has no `new` symbol; nothing to assert.
    }
    for node in bundle.graph.nodes() {
        for (target, edge) in bundle.graph.outgoing_edges(&node.id) {
            if edge.kind == EdgeKind::Calls {
                assert_ne!(
                    target.name, "new",
                    "Calls edge {} -> new must not exist (hub regression)",
                    node.id
                );
            }
        }
    }
}
