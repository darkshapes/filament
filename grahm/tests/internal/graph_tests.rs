// SPDX-License-Identifier: blessing

//! Internal tests for the `graph` module's calls-edge heuristics.
//!
//! Included from `graph/mod.rs` via `#[path]`, so tests keep access to the
//! module's items through plain `use crate::graph::...` paths.

use crate::graph::emit_calls_edges;
use crate::graph::engine::ArchitectureGraph;
use crate::graph::types::{EdgeKind, GraphNode, NodeKind};
use crate::parser::{ParsedSource, ParserRegistry, SourceSpan, SupportedLanguage};
use crate::symbols::types::{Symbol, SymbolKind, Visibility};
use crate::symbols::SymbolIndex;
use std::path::PathBuf;

fn parsed(path: &str, source: &str) -> ParsedSource {
    let registry = ParserRegistry::new();
    let mut p = registry
        .parse_source(source, SupportedLanguage::Rust)
        .expect("parse");
    p.path = Some(PathBuf::from(path));
    p
}

fn sym(id: &str, name: &str, qualified: &str, kind: SymbolKind, file: &str) -> Symbol {
    Symbol {
        id: id.to_string(),
        name: name.to_string(),
        qualified_name: qualified.to_string(),
        kind,
        visibility: Visibility::Public,
        file_path: PathBuf::from(file),
        span: SourceSpan::new(0, 0, 0, 0, 0, 0),
        signature: None,
        return_type: None,
        parameters: Vec::new(),
        parent_id: None,
        bases: Vec::new(),
        doc_comment: None,
        is_async: false,
        is_static: false,
    }
}

fn fn_sym(id: &str, name: &str, qualified: &str, file: &str) -> Symbol {
    sym(id, name, qualified, SymbolKind::Function, file)
}

/// Build a graph over the given files/symbols; return Calls edges as (caller, callee)
/// node-name pairs.
fn calls_edges(files: &[(&str, &str)], symbols: Vec<Symbol>) -> Vec<(String, String)> {
    let index = SymbolIndex::from_symbols(symbols);
    let parsed: Vec<ParsedSource> = files.iter().map(|(path, src)| parsed(path, src)).collect();

    // Seed nodes so edge endpoints resolve to names.
    let mut graph = ArchitectureGraph::new();
    for s in index.iter() {
        let id = format!("sym:{}", s.id);
        graph.add_node(
            GraphNode::new(&id, s.name.clone(), NodeKind::Function)
                .with_file_path(s.file_path.clone()),
        );
    }
    emit_calls_edges(&mut graph, &parsed, &index);

    let mut edges = Vec::new();
    for node in graph.nodes() {
        for (target, edge) in graph.outgoing_edges(&node.id) {
            if edge.kind == EdgeKind::Calls {
                edges.push((node.name.clone(), target.name.clone()));
            }
        }
    }
    edges.sort();
    edges
}

#[test]
fn hub_regression_path_new_does_not_attract_bare_new() {
    // Old heuristic: `source.contains("new(")` matched `Path::new(` -> hub edge.
    let syms = vec![
        fn_sym("a1", "run", "run", "src/main.rs"),
        fn_sym("n1", "new", "PathBuf::new", "src/path.rs"),
    ];
    let edges = calls_edges(
        &[(
            "src/main.rs",
            "fn run() {\n    let p = Path::new(\"x\");\n}\n",
        )],
        syms,
    );
    assert!(
        edges.is_empty(),
        "Path::new( must not draw an edge to a bare `new` symbol: {edges:?}"
    );
}

#[test]
fn qualified_occurrence_keeps_edge_when_bare_name_ambiguous() {
    // `process_batch` alone is ambiguous; the `processor::` qualifier saves it.
    // Two indexed callees share the suffix key; both are legitimate targets.
    let syms = vec![
        fn_sym("a1", "main", "main", "src/main.rs"),
        fn_sym(
            "b1",
            "process_batch",
            "worker::processor::process_batch",
            "src/processor.rs",
        ),
        fn_sym(
            "b2",
            "process_batch",
            "other::processor::process_batch",
            "src/other.rs",
        ),
    ];
    let edges = calls_edges(
        &[(
            "src/main.rs",
            "pub fn main() {\n    processor::process_batch();\n}\n",
        )],
        syms,
    );
    assert_eq!(
        edges,
        vec![
            ("main".to_string(), "process_batch".to_string()),
            ("main".to_string(), "process_batch".to_string()),
        ],
        "qualified occurrence must reach both same-suffix callees"
    );
}

#[test]
fn ambiguous_bare_name_attracts_no_edges() {
    let syms = vec![
        fn_sym("a1", "run", "run", "src/main.rs"),
        fn_sym("m1", "main", "main", "src/one.rs"),
        fn_sym("m2", "main", "main", "src/two.rs"),
    ];
    let edges = calls_edges(&[("src/main.rs", "fn run() {\n    main();\n}\n")], syms);
    assert!(
        edges.is_empty(),
        "ambiguous bare `main` must not match: {edges:?}"
    );
}

#[test]
fn definition_sites_produce_no_edges() {
    for decl in [
        "fn helper() {}",
        "pub fn helper() {}",
        "async fn helper() {}",
    ] {
        let syms = vec![
            fn_sym("a1", "run", "run", "src/main.rs"),
            fn_sym("h1", "helper", "helper", "src/helper.rs"),
        ];
        let edges = calls_edges(&[("src/main.rs", decl)], syms);
        assert!(
            edges.is_empty(),
            "definition `{decl}` must not match: {edges:?}"
        );
    }
}

#[test]
fn dot_receiver_suffix_matches_qualified_method() {
    // `AuthService.login(` matches `AuthService::login` via the receiver-suffix key
    // (separator spellings are interchangeable).
    let login = sym(
        "l1",
        "login",
        "AuthService::login",
        SymbolKind::Method,
        "src/auth.rs",
    );
    let syms = vec![fn_sym("a1", "run", "run", "src/main.rs"), login];
    // Source receiver `svc` is a variable, not the declared type: no edge (exact-match only).
    let edges = calls_edges(
        &[("src/main.rs", "fn run() {\n    svc.login();\n}\n")],
        syms.clone(),
    );
    assert!(
        edges.is_empty(),
        "variable-receiver call must not match an unrelated qualified method: {edges:?}"
    );
    // Declared-receiver suffix matches in both separator spellings.
    let edges = calls_edges(
        &[("src/main.rs", "fn run() {\n    AuthService::login();\n}\n")],
        syms.clone(),
    );
    assert_eq!(edges, vec![("run".to_string(), "login".to_string())]);
    let edges = calls_edges(
        &[("src/main.rs", "fn run() {\n    AuthService.login();\n}\n")],
        syms,
    );
    assert_eq!(edges, vec![("run".to_string(), "login".to_string())]);
}

#[test]
fn unambiguous_bare_name_emits_edge() {
    let syms = vec![
        fn_sym("a1", "fnA", "fnA", "src/a.ts"),
        fn_sym("b1", "fnB", "fnB", "src/b.ts"),
    ];
    let edges = calls_edges(
        &[("src/a.ts", "function fnA() {\n    return fnB();\n}")],
        syms,
    );
    assert_eq!(edges, vec![("fnA".to_string(), "fnB".to_string())]);
}

#[test]
fn self_edges_suppressed() {
    let syms = vec![fn_sym("a1", "run", "run", "src/main.rs")];
    let edges = calls_edges(&[("src/main.rs", "fn run() {\n    run();\n}\n")], syms);
    assert!(edges.is_empty(), "self-edge must be suppressed: {edges:?}");
}
