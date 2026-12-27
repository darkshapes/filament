//! Calls-edge heuristic: scope-qualified, word-boundary-aware call detection.
//!
//! Replaces the old whole-file substring scan (`source.contains("name(")`), which drew edges
//! from every function/method in a file to every same-named symbol anywhere in the index
//! (hub nodes: any `Path::new(` matched every indexed `new`).
//!
//! Resolution rules per call occurrence in the caller's file source:
//! - `X::name(` / `X.name(` resolves against callable qualified names and their trailing
//!   `Receiver::name` / `Receiver.name` suffixes (both separator spellings stored).
//! - Bare `name(` resolves only when exactly one callable in the whole index declares that
//!   bare name; ambiguous bare names require an explicit receiver qualifier.
//! - Occurrences preceded by a definition keyword (`fn`, `func`, `def`, ...) are declarations,
//!   not calls. Self-edges and duplicate edges are suppressed.

use std::collections::{HashMap, HashSet};

use super::builder::normalize_file_id;
use super::engine::ArchitectureGraph;
use super::types::{EdgeKind, GraphEdge};
use crate::parser::ParsedSource;
use crate::symbols::types::Symbol;
use crate::symbols::SymbolIndex;

/// Keywords that make a preceding identifier a definition site rather than a call.
const DEF_KEYWORDS: [&str; 22] = [
    "fn",
    "func",
    "function",
    "def",
    "pub",
    "async",
    "extern",
    "macro_rules",
    "template",
    "proc",
    "virtual",
    "override",
    "public",
    "private",
    "protected",
    "static",
    "inline",
    "const",
    "abstract",
    "open",
    "final",
    "synchronized",
];

/// Lookup tables over callable symbols for qualified and bare resolution.
struct CallableIndex {
    /// Qualified name (both separator spellings) -> symbol ids.
    by_qualified: HashMap<String, Vec<String>>,
    /// Trailing `Receiver::name` / `Receiver.name` suffix -> symbol ids.
    by_suffix: HashMap<String, Vec<String>>,
    /// Bare name -> distinct declaring symbol ids.
    by_name: HashMap<String, Vec<String>>,
}

impl CallableIndex {
    fn build(symbol_index: &SymbolIndex) -> Self {
        let mut idx = Self {
            by_qualified: HashMap::new(),
            by_suffix: HashMap::new(),
            by_name: HashMap::new(),
        };
        for sym in symbol_index.iter() {
            if !sym.is_callable() {
                continue;
            }
            let id = sym.id.clone();
            for key in qname_variants(&sym.qualified_name) {
                push_unique(&mut idx.by_qualified, &key, id.clone());
            }
            for suffix in receiver_suffixes(&sym.qualified_name) {
                push_unique(&mut idx.by_suffix, &suffix, id.clone());
            }
            push_unique(&mut idx.by_name, &sym.name, id);
        }
        idx
    }

    /// Resolve a `Receiver::name` / `Receiver.name` occurrence against qualified and
    /// receiver-suffix keys (both separator spellings are stored, so try both).
    fn resolve_qualified(&self, receiver: &str, name: &str) -> Vec<&str> {
        let mut hits: Vec<&str> = Vec::new();
        for sep in ["::", "."] {
            let key = format!("{}{}{}", receiver, sep, name);
            for table in [&self.by_qualified, &self.by_suffix] {
                for id in table.get(&key).into_iter().flatten() {
                    if !hits.contains(&id.as_str()) {
                        hits.push(id.as_str());
                    }
                }
            }
        }
        hits
    }

    /// Resolve a bare `name(` occurrence: unambiguous bare names only.
    fn resolve_bare(&self, name: &str) -> Vec<&str> {
        match self.by_name.get(name) {
            Some(ids) if ids.len() == 1 => vec![ids[0].as_str()],
            _ => Vec::new(),
        }
    }
}

fn push_unique(map: &mut HashMap<String, Vec<String>>, key: &str, id: String) {
    let entry = map.entry(key.to_string()).or_default();
    if !entry.contains(&id) {
        entry.push(id);
    }
}

/// Separator spellings of a qualified name: `\` -> `/`, then `::` and `.` variants.
fn qname_variants(qname: &str) -> Vec<String> {
    let norm = qname.replace('\\', "/");
    let dotted = norm.replace("::", ".");
    let mut out = vec![norm];
    if !out.contains(&dotted) {
        out.push(dotted);
    }
    out
}

/// Trailing `Receiver::name` suffix keys of a qualified name, both separator spellings.
///
/// Only the last two segments are kept: `worker::processor::process_batch` yields
/// `processor::process_batch` / `processor.process_batch`; `auth::AuthService::login`
/// yields `AuthService::login` / `AuthService.login`. A single-segment remainder (bare
/// `login`) is dropped: it would re-create hub behavior for any `X.login(` occurrence.
fn receiver_suffixes(qname: &str) -> Vec<String> {
    let norm = qname.replace('\\', "/");
    let mut out = Vec::new();
    // Split on both separators at once so `a::b.c` and `a.b::c` yield the same keys.
    let segs: Vec<&str> = norm.split([':', '.']).filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 {
        return out;
    }
    let suffix = segs[segs.len() - 2..].join("::");
    out.push(suffix.clone());
    out.push(suffix.replace("::", "."));
    out
}

fn is_id_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// True when the identifier run immediately before `pos` (skipping whitespace) is a
/// definition keyword; `pub fn` / `pub func` forms count via their keyword.
fn preceded_by_def_keyword(src: &str, pos: usize) -> bool {
    let mut end = pos;
    while end > 0 && src.as_bytes()[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_id_char(src.as_bytes()[start - 1]) {
        start -= 1;
    }
    let word = &src[start..end];
    !word.is_empty() && DEF_KEYWORDS.contains(&word)
}

/// True when the char before `pos` can end an identifier (`X::name(` receiver start).
fn preceded_by_id_char(src: &str, pos: usize) -> bool {
    pos > 0 && is_id_char(src.as_bytes()[pos - 1])
}

/// True when the identifier starting at `pos` is preceded by a `::` separator, i.e. it is a
/// mid-chain segment (`Foo::bar::baz(`), not a qualified-call receiver (`Foo::bar(`).
fn starts_after_double_colon(src: &str, pos: usize) -> bool {
    pos >= 2 && src.as_bytes()[pos - 1] == b':' && src.as_bytes()[pos - 2] == b':'
}

/// Emit `Calls` edges by scanning each parsed file's source for resolved call sites.
///
/// Callers are every callable symbol declared in the file (file-scoped, as before); edge
/// order follows file and symbol iteration order (deterministic).
pub fn emit_calls_edges(
    graph: &mut ArchitectureGraph,
    parsed_files: &[ParsedSource],
    symbol_index: &SymbolIndex,
) {
    let callables = CallableIndex::build(symbol_index);
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for parsed in parsed_files {
        let Some(path) = &parsed.path else { continue };
        let file_id = normalize_file_id(path);

        let callers: Vec<&Symbol> = symbol_index
            .iter()
            .filter(|s| s.is_callable() && normalize_file_id(&s.file_path) == file_id)
            .collect();

        for caller in callers {
            let caller_node_id = format!("sym:{}", caller.id);
            let occ = scan_occurrences(&parsed.source);
            for (receiver, name, pos) in occ {
                if preceded_by_def_keyword(&parsed.source, pos) {
                    continue;
                }
                let hits = match receiver {
                    Some(recv) => callables.resolve_qualified(recv, name),
                    None => callables.resolve_bare(name),
                };
                for callee_id in hits {
                    if callee_id == caller.id {
                        continue;
                    }
                    let key = (caller_node_id.clone(), callee_id.to_string());
                    if seen.insert(key) {
                        graph.add_edge(
                            &caller_node_id,
                            &format!("sym:{}", callee_id),
                            GraphEdge::new(EdgeKind::Calls),
                        );
                    }
                }
            }
        }
    }
}

/// Scan `src` for call occurrences: `name(` and `Receiver::name(` / `Receiver.name(`.
///
/// Returns `(receiver, name, ident_start_byte)` triples in source order; the position points
/// at the identifier start so callers can check for preceding definition keywords
/// (`pub fn name(` must not read as a call).
fn scan_occurrences(src: &str) -> Vec<(Option<&str>, &str, usize)> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        // Identifier start: not preceded by an identifier char.
        if !is_id_char(bytes[i]) || preceded_by_id_char(src, i) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_id_char(bytes[i]) {
            i += 1;
        }
        let word = &src[start..i];

        // Qualified form: `word sep name (`.
        // The receiver must start a fresh identifier run: a preceding `::` means this is a
        // mid-chain segment (`Foo::bar::baz(`), not a receiver. A preceding `.` (method
        // call on a value) is a legitimate receiver (`svc.login(`).
        if i < bytes.len()
            && (bytes[i] == b':' || bytes[i] == b'.')
            && !(bytes[i] == b':' && starts_after_double_colon(src, start))
        {
            let sep_len = if bytes[i] == b':' && i + 1 < bytes.len() && bytes[i + 1] == b':' {
                2
            } else {
                1
            };
            let name_start = i + sep_len;
            if name_start < bytes.len() && is_id_char(bytes[name_start]) {
                let mut k = name_start;
                while k < bytes.len() && is_id_char(bytes[k]) {
                    k += 1;
                }
                if k < bytes.len() && bytes[k] == b'(' {
                    out.push((Some(word), &src[name_start..k], start));
                    i = k + 1;
                    continue;
                }
            }
        }

        // Bare form: `word(`.
        if i < bytes.len() && bytes[i] == b'(' {
            out.push((None, word, start));
        }
        i = i.max(start + 1);
    }
    out
}
#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::graph::types::{GraphNode, NodeKind};
    use crate::parser::{ParserRegistry, SourceSpan, SupportedLanguage};
    use crate::symbols::types::{SymbolKind, Visibility};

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
}
