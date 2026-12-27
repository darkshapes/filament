//! Integration test: edge-kind parsing and the kind-filtered blast radius traversal.

use grahm::graph::{
    default_traversal_kinds, ArchitectureGraph, EdgeKind, EdgeKindParseError, GraphEdge, GraphNode,
    NodeKind,
};
use std::collections::HashSet;

#[test]
fn from_str_round_trips_every_dependency_kind() {
    for kind in [
        EdgeKind::Imports,
        EdgeKind::Calls,
        EdgeKind::RoutesTo,
        EdgeKind::InheritsFrom,
        EdgeKind::DependsOn,
    ] {
        let parsed: EdgeKind = kind.to_string().parse().expect("display string parses");
        assert_eq!(parsed, kind);
    }
}

#[test]
fn from_str_is_case_insensitive() {
    for input in ["IMPORTS", "Imports", "iMpOrTs"] {
        assert_eq!(input.parse(), Ok(EdgeKind::Imports));
    }
}

#[test]
fn from_str_rejects_unknown_kind_listing_valid_options() {
    let err = "bogus".parse::<EdgeKind>().unwrap_err();
    assert_eq!(err, EdgeKindParseError::Unknown("bogus".to_string()));

    let message = err.to_string();
    for kind in [
        "imports",
        "calls",
        "routes_to",
        "inherits_from",
        "depends_on",
    ] {
        assert!(
            message.contains(kind),
            "error message omits '{kind}': {message}"
        );
    }
}

#[test]
fn from_str_rejects_contains_with_distinct_message() {
    for input in ["contains", "CONTAINS", "Contains"] {
        let err = input.parse::<EdgeKind>().unwrap_err();
        assert_eq!(err, EdgeKindParseError::Contains);
        let message = err.to_string();
        assert!(message.contains("not a"), "unclear message: {message}");
        assert!(!message.contains("unknown edge kind"), "{message}");
    }
}

/// Build: root <- dependent (via `kind`), plus a Contains edge from `container`.
fn graph_with_dependent(kind: EdgeKind) -> ArchitectureGraph {
    let mut graph = ArchitectureGraph::new();
    for id in ["container", "root", "dependent"] {
        graph.add_node(GraphNode::new(id, id, NodeKind::Function));
    }
    graph.add_edge("container", "root", GraphEdge::new(EdgeKind::Contains));
    graph.add_edge("dependent", "root", GraphEdge::new(kind));
    graph
}

fn allow(kinds: &[EdgeKind]) -> HashSet<EdgeKind> {
    kinds.iter().copied().collect()
}

#[test]
fn blast_radius_with_kinds_skips_calls_only_dependent_when_imports_only() {
    let graph = graph_with_dependent(EdgeKind::Calls);

    let imports_only = graph
        .blast_radius_with_kinds("root", None, &allow(&[EdgeKind::Imports]))
        .expect("known node");
    assert!(imports_only.direct_dependents.is_empty());
    assert_eq!(imports_only.total_impacted_nodes, 0);
}

#[test]
fn blast_radius_with_kinds_follows_calls_when_allowed() {
    let graph = graph_with_dependent(EdgeKind::Calls);

    let with_calls = graph
        .blast_radius_with_kinds("root", None, &allow(&[EdgeKind::Calls]))
        .expect("known node");
    assert_eq!(with_calls.direct_dependents, vec!["dependent".to_string()]);
    assert_eq!(with_calls.total_impacted_nodes, 1);
}

#[test]
fn blast_radius_with_kinds_follows_only_the_allowed_kinds() {
    let graph = graph_with_dependent(EdgeKind::Imports);

    // The allow set is authoritative: `container` is reachable only via a Contains edge.
    let with_contains = graph
        .blast_radius_with_kinds("root", None, &allow(&[EdgeKind::Contains]))
        .expect("known node");
    assert_eq!(
        with_contains.direct_dependents,
        vec!["container".to_string()]
    );

    let without = graph
        .blast_radius_with_kinds("root", None, &allow(&[EdgeKind::Imports]))
        .expect("known node");
    assert_eq!(without.direct_dependents, vec!["dependent".to_string()]);
}

#[test]
fn default_blast_radius_matches_all_but_contains_allow_set() {
    for kind in [
        EdgeKind::Imports,
        EdgeKind::Calls,
        EdgeKind::RoutesTo,
        EdgeKind::InheritsFrom,
        EdgeKind::DependsOn,
    ] {
        let graph = graph_with_dependent(kind);
        assert_eq!(
            graph.blast_radius("root", None),
            graph.blast_radius_with_kinds("root", None, &default_traversal_kinds()),
            "default diverged for {kind}"
        );
        let default = graph.blast_radius("root", None).expect("known node");
        assert_eq!(default.direct_dependents, vec!["dependent".to_string()]);
    }
}

#[test]
fn default_blast_radius_excludes_contains_dependents() {
    let graph = graph_with_dependent(EdgeKind::Calls);
    let default = graph.blast_radius("root", None).expect("known node");
    assert!(!default.direct_dependents.contains(&"container".to_string()));
}

#[test]
fn blast_radius_with_kinds_respects_max_depth() {
    let mut graph = ArchitectureGraph::new();
    for id in ["a", "b", "c"] {
        graph.add_node(GraphNode::new(id, id, NodeKind::Function));
    }
    graph.add_edge("b", "a", GraphEdge::new(EdgeKind::Imports));
    graph.add_edge("c", "b", GraphEdge::new(EdgeKind::Imports));

    let shallow = graph
        .blast_radius_with_kinds("a", Some(1), &default_traversal_kinds())
        .expect("known node");
    assert_eq!(shallow.direct_dependents, vec!["b".to_string()]);
    assert_eq!(shallow.transitive_dependents, Vec::<String>::new());

    let deep = graph
        .blast_radius_with_kinds("a", Some(2), &default_traversal_kinds())
        .expect("known node");
    assert_eq!(deep.transitive_dependents, vec!["c".to_string()]);
}

#[test]
fn blast_radius_with_kinds_returns_none_for_unknown_node() {
    let graph = ArchitectureGraph::new();
    assert!(graph
        .blast_radius_with_kinds("missing", None, &default_traversal_kinds())
        .is_none());
}
