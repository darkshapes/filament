//! Integration test: GraphBuilder outputs InheritsFrom edges from child class symbols
//! to matching base class symbol nodes (child -> base direction).

use grahm::dependencies::analyzer::DependencyAnalysisResult;
use grahm::graph::{ArchitectureGraph, EdgeKind, GraphBuilder, NodeKind};
use grahm::parser::{ParserRegistry, SupportedLanguage};
use grahm::structure::analyzer::ApplicationStructureResult;
use grahm::symbols::extractor::{DefaultSymbolExtractor, SymbolExtractor};
use grahm::symbols::SymbolIndex;
use std::path::PathBuf;

/// Parse the given Python source and build a graph from it.
fn build_python_graph(source: &str) -> ArchitectureGraph {
    let registry = ParserRegistry::new();
    let extractor = DefaultSymbolExtractor::new();
    let builder = GraphBuilder::new();

    let mut parsed = registry
        .parse_source(source, SupportedLanguage::Python)
        .unwrap();
    let path = PathBuf::from("src/models.py");
    parsed.path = Some(path.clone());

    let mut symbol_index = SymbolIndex::new();
    let symbols = extractor.extract_symbols(&parsed);
    symbol_index.extend(symbols);

    let dep_results = DependencyAnalysisResult {
        imports: Vec::new(),
        exports: Vec::new(),
        internal_dependencies: std::collections::HashMap::new(),
        external_dependencies: std::collections::HashMap::new(),
        unique_external_packages: Vec::new().into_iter().collect(),
        cycles: Vec::new(),
        stats: grahm::dependencies::analyzer::DependencyStats::default(),
    };

    let structure_results = ApplicationStructureResult {
        entrypoints: Vec::new(),
        routes: Vec::new(),
        data_models: Vec::new(),
        summary: grahm::structure::analyzer::StructureSummary::default(),
    };

    builder.build(&[parsed], &symbol_index, &dep_results, &structure_results)
}

/// Find a node id by name and kind (node ids are `sym:{16-hex}`).
fn find_node_id(graph: &ArchitectureGraph, name: &str, kind: NodeKind) -> String {
    graph
        .nodes()
        .find(|n| n.name == name && n.kind == kind)
        .unwrap_or_else(|| panic!("node {name:?} with kind {kind:?} not found"))
        .id
        .clone()
}

#[test]
fn emits_inherits_from_edges_child_to_base() {
    let source = r#"
class Base:
    pass

class Child(Base):
    pass
"#;
    let graph = build_python_graph(source);

    // Edge kind counter sees at least one InheritsFrom edge.
    let inherits_count = graph
        .count_edges_by_kind()
        .get(&EdgeKind::InheritsFrom)
        .copied()
        .unwrap_or(0);
    assert!(
        inherits_count >= 1,
        "expected InheritsFrom edge, got {inherits_count}"
    );

    let base_id = find_node_id(&graph, "Base", NodeKind::Class);
    let child_id = find_node_id(&graph, "Child", NodeKind::Class);

    // Child -> Base direction: the child depends on the base.
    let child_out = graph.outgoing_edges(&child_id);
    assert!(
        child_out
            .iter()
            .any(|(n, e)| e.kind == EdgeKind::InheritsFrom && n.id == base_id),
        "Child should have an InheritsFrom edge to Base"
    );

    // Base has no outgoing InheritsFrom edge back to Child.
    let base_out = graph.outgoing_edges(&base_id);
    assert!(
        !base_out
            .iter()
            .any(|(n, e)| e.kind == EdgeKind::InheritsFrom && n.id == child_id),
        "Base should not have an InheritsFrom edge to Child"
    );
}

#[test]
fn unknown_base_produces_no_edges_or_phantom_nodes() {
    let source = r#"
class Base:
    pass

class Child(MysteryBase):
    pass
"#;
    let graph = build_python_graph(source);

    let child_id = find_node_id(&graph, "Child", NodeKind::Class);

    // Unresolved bases are skipped: no InheritsFrom edges, no phantom nodes.
    let child_out = graph.outgoing_edges(&child_id);
    assert!(
        !child_out
            .iter()
            .any(|(_, e)| e.kind == EdgeKind::InheritsFrom),
        "unresolved base must not produce an InheritsFrom edge"
    );
    assert!(
        graph
            .count_edges_by_kind()
            .get(&EdgeKind::InheritsFrom)
            .copied()
            .unwrap_or(0)
            == 0,
        "unresolved base must not produce any InheritsFrom edge"
    );
    assert!(
        !graph.nodes().any(|n| n.name == "MysteryBase"),
        "unresolved base must not create a phantom node"
    );

    // Node count is exactly: 1 file + 2 classes (no extras).
    assert_eq!(graph.node_count(), 3);
}
