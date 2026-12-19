# Public errors are anyhow-based (1.5): both backends convert into one error path.

# Direct model-layer deps for `fila model` (download + cache preflight). Both are

# already in the lockfile via dgrep; dgrep's default features include fastembed's

# `hf-hub`, so this resolves to the same crates.

the dev sandbox denies the syscall heed/LMDB needs, so the

# Benchmarks will be added later

# [[bench]]

# name = "embedding_bench"

# harness = false

#

# [[bench]]

# name = "chunking_bench"

# harness = false

# Stage 02 Dependencies (AST parsing, symbols, graph)

# Filament workspace sibling (../fila-hash),

# Engine

# Deterministic

# fila-cli

Shared command line crate for `filament` package.

# Cross-crate consistency test (5.1): the two workspace consumers whose

# `fila:file:v1:` fingerprints must agree. Dev-only, so no dependency cycle.

Keep first-index progress out of JSON output (#2)
The embed cache, batch embedder and vector store printed with plain
println!, so a first `fila index --format json` still wrote "Checking
cache" and "Embedded N chunks" lines ahead of the JSON. They now use
info_print! like the rest of dgrep's progress output.

‎brahm/src/dependencies/languages/javascript.rs‎
+5
-1
Lines changed: 5 additions & 1 deletion
Original file line number Original file line Diff line number Diff line change
@@ -84,7 +84,11 @@ fn extract_import_statement(
}
}
"namespace_import" => {
"namespace_import" => {
kind = ImportKind::Wildcard;
kind = ImportKind::Wildcard;
if let Some(alias_node) = clause_child.child_by_field_name("alias") {
let mut cursor = clause_child.walk();
let alias = clause_child
.named_children(&mut cursor)
.find(|child| child.kind() == "identifier");
if let Some(alias_node) = alias {
specifiers.push(ImportSpecifier::with_alias(
specifiers.push(ImportSpecifier::with_alias(
"_",
"_",
parsed.node_text(&alias_node).trim(),
parsed.node_text(&alias_node).trim(),
‎brahm/src/graph/builder.rs‎
+318
-35
Lines changed: 318 additions & 35 deletions
Original file line number Original file line Diff line number Diff line change
@@ -1,14 +1,16 @@
//! Assembly and construction of the architecture graph from parsed code, symbols, dependencies, and structure.
//! Assembly and construction of the architecture graph from parsed code, symbols, dependencies, and structure.
use std::collections::HashMap;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::path::Path;

use tree_sitter::Node;
use super::engine::ArchitectureGraph;
use super::engine::ArchitectureGraph;
use super::types::{EdgeKind, GraphEdge, GraphNode, NodeKind};
use super::types::{EdgeKind, GraphEdge, GraphNode, NodeKind};
use crate::dependencies::analyzer::DependencyAnalysisResult;
use crate::dependencies::{DependencyAnalysisResult, ImportKind};
use crate::parser::ParsedSource;
use crate::parser::{ParsedSource, SupportedLanguage};
use crate::structure::analyzer::ApplicationStructureResult;
use crate::structure::analyzer::ApplicationStructureResult;
use crate::symbols::types::SymbolKind;
use crate::symbols::types::{Symbol, SymbolKind, Visibility};
use crate::symbols::SymbolIndex;
use crate::symbols::SymbolIndex;

/// Builder responsible for converting static analysis findings into an interconnected architecture graph.
/// Builder responsible for converting static analysis findings into an interconnected architecture graph.
@@ -219,50 +221,331 @@ impl GraphBuilder {
}
}
}
}

        // 6. Calls / Invocation relationships: Heuristic matching
        // 6. Only link a call when the name has a single candidate. Prefer
        // declarations in the same file over matches elsewhere in the repo.
        let global = unique_callables(symbol_index.iter());
        let mut imports: HashMap<&Path, HashSet<&str>> = HashMap::new();
        let mut namespaces = HashMap::new();
        for import in &dependency_results.imports {
            if import.kind == ImportKind::Wildcard {
                for spec in &import.specifiers {
                    if spec.name == "*" {
                        namespaces.insert(
                            (import.source_file.as_path(), spec.local_name()),
                            import.resolved_target.as_deref(),
                        );
                    }
                }
            }
            if matches!(
                import.kind,
                ImportKind::Named | ImportKind::Default | ImportKind::Wildcard
            ) {
                imports
                    .entry(&import.source_file)
                    .or_default()
                    .extend(import.specifiers.iter().map(|s| s.local_name()));
            }
        }
        for parsed in parsed_files {
        for parsed in parsed_files {
            let file_symbols: Vec<_> = symbol_index
            let Some(path) = parsed.file_path() else {
                .iter()
                continue;
                .filter(|s| {
            };
                    parsed
            let spans: HashMap<_, _> = symbol_index
                        .path
                .get_by_file(path)
                        .as_ref()
                .into_iter()
                        .map(|p| normalize_file_id(p) == normalize_file_id(&s.file_path))
                .filter(|sym| matches!(sym.kind, SymbolKind::Function | SymbolKind::Method))
                        .unwrap_or(false)
                .map(|sym| (sym.span.start_byte..sym.span.end_byte, sym))
                })
                .collect();
                .collect();
            if spans.is_empty() {
            for caller in &file_symbols {
                continue;
                if caller.kind != SymbolKind::Function && caller.kind != SymbolKind::Method {
            }
            let local = unique_callables(spans.values().copied());
            let js = matches!(
                parsed.language,
                SupportedLanguage::JavaScript
                    | SupportedLanguage::TypeScript
                    | SupportedLanguage::Tsx
            );
            let bindings = if js { imports.get(path) } else { None };
            let mut helpers = LocalHelpers::default();
            let mut calls = BTreeMap::new();
            let mut stack = vec![(parsed.root_node(), None)];
            while let Some((node, parent)) = stack.pop() {
                if js && parent.is_some() && node.kind() == "statement_block" {
                    helpers.index_block(parsed, node);
                }
                let owner = match node.kind() {
                    "method_definition" if node.parent().is_some_and(|p| p.kind() == "object") => {
                        parent.map(|(sym, _)| (sym, EdgeKind::CallsViaNested))
                    }
                    "function_declaration"
                    | "generator_function_declaration"
                    | "function_definition"
                    | "function_item"
                    | "method_definition"
                    | "method_declaration"
                    | "constructor_declaration" => spans
                        .get(&node.byte_range())
                        .map(|&sym| (sym, EdgeKind::Calls)),
                    "arrow_function" | "function_expression" if is_inline_callback(node) => parent
                        .map(|(sym, kind)| {
                            (
                                sym,
                                if kind == EdgeKind::CallsViaNested {
                                    kind
                                } else {
                                    EdgeKind::CallsViaCallback
                                },
                            )
                        }),
                    "arrow_function" | "function_expression" => node
                        .parent()
                        .and_then(|decl| spans.get(&decl.byte_range()))
                        .map(|&sym| (sym, EdgeKind::Calls)),
                    "closure_expression" | "func_literal" | "lambda" | "lambda_expression" => None,
                    _ => parent,
                };
                // Local helpers are walked from references, never from declarations.
                if js && parent.is_some() && owner.is_none() {
                    continue;
                    continue;
                }
                }
                if let Some((sym, _)) = owner {
                    if let Some(body) = helpers.referenced_body(parsed, node) {
                        stack.push((body, Some((sym, EdgeKind::CallsViaNested))));
                    }
                }
                let mut cursor = node.walk();
                stack.extend(node.named_children(&mut cursor).map(|child| (child, owner)));


                let caller_node_id = format!("sym:{}", caller.id);
                let (Some((caller, kind)), Some(target)) = (owner, call_target(node)) else {
                    continue;
                // Scan caller signature / doc / source context for known target symbol calls
                };
                for callee in symbol_index.iter() {
                let Some(name) = callable_identifier(target, parsed) else {
                    if callee.id == caller.id {
                    continue;
                        continue;
                };
                let bare = js && target.kind() == "identifier";
                if bare && helpers.lookup(name, node).is_some() {
                    continue;
                }
                let by_name = || {
                    local
                        .get(name)
                        .or_else(|| global.get(name))
                        .copied()
                        .flatten()
                };
                let callee = if js && target.kind() == "member_expression" {
                    // Only a module namespace can identify a free function by property name.
                    let namespace = target
                        .child_by_field_name("object")
                        .filter(|obj| obj.kind() == "identifier")
                        .and_then(|obj| namespaces.get(&(path, parsed.node_text(&obj))));
                    match namespace {
                        Some(Some(module)) => exported_function(symbol_index, module, name),
                        Some(None) => None,
                        None => by_name().filter(|sym| sym.kind == SymbolKind::Method),
                    }
                    }
                    if callee.kind != SymbolKind::Function && callee.kind != SymbolKind::Method {
                } else {
                        continue;
                    by_name()
                };
                let Some(callee) = callee else { continue };
                // In ES modules, a bare call to a local binding (e.g. a React setter)
                // must not match a same-named function in an unrelated module.
                if bare
                    && callee.file_path != path
                    && bindings.is_some_and(|names| !names.contains(name))
                {
                    continue;
                }
                if caller.id != callee.id {
                    // Prefer the least indirect path regardless of traversal order.
                    let edge = calls.entry((&caller.id, &callee.id)).or_insert(kind);
                    if kind == EdgeKind::Calls || *edge == EdgeKind::CallsViaNested {
                        *edge = kind;
                    }
                    }
                }
            }
            for ((caller, callee), kind) in calls {
                graph.add_edge(
                    &format!("sym:{caller}"),
                    &format!("sym:{callee}"),
                    GraphEdge::new(kind),
                );
            }
        }
        graph
    }

}

                    let call_pattern = format!("{}(", callee.name);

// Index each JS block before descending so references can precede declarations.
if parsed.source.contains(&call*pattern) {
// Only follow used helpers, once per body, even in mutually recursive code.
// Avoid adding duplicate edges #[derive(Default)]
let callee_node_id = format!("sym:{}", callee.id);
struct LocalHelpers<'a> {
graph.add_edge(
by_name: HashMap<&'a str, Vec<(Node<'a>, Node<'a>)>>,
&caller_node_id,
visited: HashSet<usize>,
&callee_node_id,
}
GraphEdge::new(EdgeKind::Calls),
);
impl<'a> LocalHelpers<'a> {
fn index_block(&mut self, parsed: &'a ParsedSource, block: Node<'a>) {
let mut cursor = block.walk();
for statement in block.named_children(&mut cursor) {
match statement.kind() {
"function_declaration" | "generator_function_declaration" => {
self.record(parsed, block, statement, statement);
}
"lexical_declaration" | "variable_declaration" => {
let mut cursor = statement.walk();
for decl in statement.named_children(&mut cursor) {
if let Some(value) = decl.child_by_field_name("value") {
if matches!(value.kind(), "arrow_function" | "function_expression") {
self.record(parsed, block, decl, value);
}
}
}
}
}
}
* => {}
}
}
}
}
}

        graph
    fn record(
        &mut self,
        parsed: &'a ParsedSource,
        block: Node<'a>,
        decl: Node<'a>,
        function: Node<'a>,
    ) {
        if let (Some(name), Some(body)) = (
            decl.child_by_field_name("name"),
            function.child_by_field_name("body"),
        ) {
            self.by_name
                .entry(parsed.node_text(&name))
                .or_default()
                .push((block, body));
        }
    }
    fn lookup(&self, name: &str, site: Node<'a>) -> Option<Node<'a>> {
        self.by_name
            .get(name)?
            .iter()
            .rev()
            .find(|(block, _)| block.byte_range().contains(&site.start_byte()))
            .map(|(_, body)| *body)
    }
    fn referenced_body(&mut self, parsed: &ParsedSource, node: Node<'a>) -> Option<Node<'a>> {
        if self.by_name.is_empty()
            || !matches!(node.kind(), "identifier" | "shorthand_property_identifier")
        {
            return None;
        }
        let body = self.lookup(parsed.node_text(&node), node)?;
        let parent = node.parent()?;
        if parent.child_by_field_name("name") == Some(node)
            || matches!(
                parent.kind(),
                "formal_parameters" | "required_parameter" | "optional_parameter"
            )
            || parent.child_by_field_name("parameter") == Some(node)
        {
            return None;
        }
        self.visited.insert(body.id()).then_some(body)
    }

}
// Look through expression wrappers, but stop at a local binding or function boundary.
fn is*inline_callback(mut node: Node<'*>) -> bool {
while let Some(parent) = node.parent() {
match parent.kind() {
"arguments" | "jsx*expression" => return true,
"pair" if parent.child_by_field_name("value") == Some(node) => node = parent,
"object"
| "parenthesized_expression"
| "as_expression"
| "satisfies_expression"
| "type_assertion"
| "non_null_expression"
| "ternary_expression"
| "binary_expression" => node = parent,
* => break,
}
}
false
}
// A present but ambiguous name must also block fallback to a different scope.
fn unique*callables<'a>(
symbols: impl Iterator<Item = &'a Symbol>,
) -> HashMap<&'a str, Option<&'a Symbol>> {
let mut names = HashMap::new();
for sym in symbols {
if matches!(sym.kind, SymbolKind::Function | SymbolKind::Method) {
names
.entry(sym.name.as_str())
.and_modify(|value| \*value = None)
.or_insert(Some(sym));
}
}
names
}
fn exported_function<'a>(index: &'a SymbolIndex, module: &Path, name: &str) -> Option<&'a Symbol> {
let mut matches = index.get_by_name(name).into_iter().filter(|sym| {
sym.file_path == module
&& sym.kind == SymbolKind::Function
&& sym.visibility == Visibility::Public
});
let first = matches.next()?;
matches.next().is_none().then_some(first)
}
fn call_target(node: Node<'*>) -> Option<Node<'_>> {
let mut target = match node.kind() {
"call_expression" | "call" => node.child_by_field_name("function")?,
"method_invocation" => node.child_by_field_name("name")?,
_ => return None,
};
while target.kind() == "parenthesized*expression" {
target = target.named_child(0)?;
}
Some(target)
}
fn callable_identifier<'a>(node: Node<'*>, parsed: &'a ParsedSource) -> Option<&'a str> {
match node.kind() {
"identifier"
| "field*identifier"
| "property_identifier"
| "private_property_identifier" => {
let name = parsed.node_text(&node).trim();
(!name.is_empty()).then_some(name)
}
"member_expression" | "field_expression" | "selector_expression" | "attribute" => {
let member = node
.child_by_field_name("property")
.or_else(|| node.child_by_field_name("field"))
.or_else(|| node.child_by_field_name("attribute"))?;
callable_identifier(member, parsed)
}
"scoped_identifier" | "qualified_identifier" => {
let name = node.child_by_field_name("name")?;
callable_identifier(name, parsed)
}
"generic_function" | "template_function" | "template_method" => {
let target = node
.child_by_field_name("function")
.or_else(|| node.child_by_field_name("name"))?;
callable_identifier(target, parsed)
}
"parenthesized_expression" => {
let inner = node.named_child(0)?;
callable_identifier(inner, parsed)
}
* => None,
}
}
}
}

‎brahm/src/graph/engine.rs‎
+31
-29
Lines changed: 31 additions & 29 deletions
Original file line number Original file line Diff line number Diff line change
@@ -195,39 +195,41 @@ impl ArchitectureGraph {
cycles
cycles
}
}

    /// Incoming dependencies in order of distance. A file or class that
    /// contains a function is not itself a caller.
    pub fn dependents_with_depth(
        &self,
        id: &str,
        max_depth: Option<usize>,
    ) -> Option<Vec<(&GraphNode, usize)>> {
        let &start = self.node_map.get(id)?;
        let mut dependents = Vec::new();
        let mut visited = HashSet::from([start]);
        let mut queue = VecDeque::from([(start, 0)]);
        while let Some((current, depth)) = queue.pop_front() {
            if max_depth.is_some_and(|limit| depth >= limit) {
                continue;
            }
            for edge in self.graph.edges_directed(current, Direction::Incoming) {
                if edge.weight().kind != EdgeKind::Contains && visited.insert(edge.source()) {
                    dependents.push((&self.graph[edge.source()], depth + 1));
                    queue.push_back((edge.source(), depth + 1));
                }
            }
        }
        Some(dependents)
    }
    /// Compute the blast radius of modifying a node.
    /// Compute the blast radius of modifying a node.
    ///
    /// In an architectural graph, edges point from dependent -> dependency (e.g., A imports B).
    /// Therefore, if component B changes, any component that imports or calls B (incoming edges to B)
    /// is impacted.
    pub fn blast_radius(&self, id: &str, max_depth: Option<usize>) -> Option<BlastRadiusReport> {
    pub fn blast_radius(&self, id: &str, max_depth: Option<usize>) -> Option<BlastRadiusReport> {
        let &start_idx = self.node_map.get(id)?;
        let max_d = max_depth.unwrap_or(usize::MAX);
        let mut direct_dependents = Vec::new();
        let mut direct_dependents = Vec::new();
        let mut transitive_dependents = Vec::new();
        let mut transitive_dependents = Vec::new();
        let mut visited = HashSet::new();
        for (node, distance) in self.dependents_with_depth(id, max_depth)? {
        visited.insert(start_idx);
            if distance == 1 {
                direct_dependents.push(node.id.clone());
        // Queue: (NodeIndex, depth)
            } else {
        let mut queue = VecDeque::new();
                transitive_dependents.push(node.id.clone());
        queue.push_back((start_idx, 0));
        while let Some((curr_idx, depth)) = queue.pop_front() {
            if depth >= max_d {
                continue;
            }
            for neighbor_idx in self.graph.neighbors_directed(curr_idx, Direction::Incoming) {
                if visited.insert(neighbor_idx) {
                    let neighbor_id = self.graph[neighbor_idx].id.clone();
                    if depth == 0 {
                        direct_dependents.push(neighbor_id.clone());
                    } else {
                        transitive_dependents.push(neighbor_id.clone());
                    }
                    queue.push_back((neighbor_idx, depth + 1));
                }
            }
            }
        }
        }

‎brahm/src/graph/types.rs‎
+6
Lines changed: 6 additions & 0 deletions
Original file line number Original file line Diff line number Diff line change
@@ -100,6 +100,10 @@ pub enum EdgeKind {
Imports,
Imports,
/// Execution invocation (e.g., Function calls Function).
/// Execution invocation (e.g., Function calls Function).
Calls,
Calls,
/// An inline callback inside the source symbol calls the target.
CallsViaCallback,
/// A nested helper or object method inside the source symbol calls the target.
CallsViaNested,
/// Routing relationship (e.g., ApiRoute routes to Handler function).
/// Routing relationship (e.g., ApiRoute routes to Handler function).
RoutesTo,
RoutesTo,
/// Inheritance or interface implementation (e.g., Class inherits Class, Struct implements Interface).
/// Inheritance or interface implementation (e.g., Class inherits Class, Struct implements Interface).
@@ -114,6 +118,8 @@ impl std::fmt::Display for EdgeKind {
EdgeKind::Contains => write!(f, "contains"),
EdgeKind::Contains => write!(f, "contains"),
EdgeKind::Imports => write!(f, "imports"),
EdgeKind::Imports => write!(f, "imports"),
EdgeKind::Calls => write!(f, "calls"),
EdgeKind::Calls => write!(f, "calls"),
EdgeKind::CallsViaCallback => write!(f, "calls*via_callback"),
EdgeKind::CallsViaNested => write!(f, "calls_via_nested"),
EdgeKind::RoutesTo => write!(f, "routes_to"),
EdgeKind::RoutesTo => write!(f, "routes_to"),
EdgeKind::InheritsFrom => write!(f, "inherits_from"),
EdgeKind::InheritsFrom => write!(f, "inherits_from"),
EdgeKind::DependsOn => write!(f, "depends_on"),
EdgeKind::DependsOn => write!(f, "depends_on"),
‎brahm/src/symbols/languages/javascript.rs‎
+1
-1
Lines changed: 1 addition & 1 deletion
Original file line number Original file line Diff line number Diff line change
@@ -42,7 +42,7 @@ fn extract_nodes(
symbols,
symbols,
);
);
}
}
"function_declaration" => {
"function_declaration" | "generator_function_declaration" => {
if let Some(sym) = extract_function(
if let Some(sym) = extract_function(
parsed,
parsed,
file_path,
file_path,
‎brahm/tests/graph_calls.rs‎
+233
Lines changed: 233 additions & 0 deletions
Original file line number Diff line number Diff line change
@@ -0,0 +1,233 @@
use brahm::graph::{EdgeKind, GraphBuilder};
use brahm::parser::{ParserRegistry, SupportedLanguage::\*};
use brahm::symbols::extractor::{DefaultSymbolExtractor, SymbolExtractor};
use brahm::symbols::SymbolIndex;
fn calls(files: &[(&str, brahm::parser::SupportedLanguage, &str)]) -> Vec<String> {
let registry = ParserRegistry::new();
let extractor = DefaultSymbolExtractor::new();
let mut parsed = Vec::new();
let mut index = SymbolIndex::new();
for &(path, language, source) in files {
let mut file = registry.parse_source(source, language).unwrap();
file.path = Some(path.into());
index.extend(extractor.extract_symbols(&file));
parsed.push(file);
}
let graph =
GraphBuilder::new().build(&parsed, &index, &Default::default(), &Default::default());
let mut calls = Vec::new();
for caller in graph.nodes() {
for (target, edge) in graph.outgoing_edges(&caller.id) {
let arrow = match edge.kind {
EdgeKind::Calls => "->",
EdgeKind::CallsViaCallback => "~>",
EdgeKind::CallsViaNested => "=>",
* => continue,
};
let path = target.file_path.as_ref().unwrap();
calls.push(format!(
"{} {arrow} {}:{}",
caller.name,
path.display(),
target.name
));
}
}
calls.sort();
calls
} #[test]
fn only_real_calls_link_their_enclosing_functions_once() {
let edges = calls(&[(
"auth.ts",
TypeScript,
r#"
function validate() {}
function clear() {}
const login = () => { validate (); validate() }
function logout() { clear() }
function idle() { /* clear() */ return "validate()" }
function outer() {
function inner() { validate() }
const later = () => clear()
}
"#,
)]);
assert_eq!(
edges,
["login -> auth.ts:validate", "logout -> auth.ts:clear"]
);
} #[test]
fn prefer_local_definitions_and_skip_ambiguous_names() {
let edges = calls(&[
(
"a.js",
JavaScript,
"const run = () => check(); function check() {}",
),
("b.js", JavaScript, "function check() {}"),
("c.js", JavaScript, "function ambiguous() { check() }"),
]);
assert_eq!(edges, ["run -> a.js:check"]);
} #[test]
fn rust_methods_and_qualified_calls() {
let edges = calls(&[
("lib.rs", Rust, "struct Job; impl Job { fn run(&self) { self.end(); } fn end(&self) { util::save(); } }"),
("util.rs", Rust, "pub fn save() {}"),
]);
assert_eq!(edges, ["end -> util.rs:save", "run -> lib.rs:end"]);
} #[test]
fn direct_calls_across_grammars() {
for (language, source) in [
(Python, "def run():\n check()\ndef check():\n pass\n"),
(
Go,
"package main\nfunc run() { check() }\nfunc check() {}\n",
),
(
Java,
"class App { void run() { check(); } void check() {} }",
),
(C, "void check(void) {} void run(void) { check(); }"),
(Cpp, "void check() {} void run() { check(); }"),
(Tsx, "function run() { check() } function check() {}"),
] {
let edges = calls(&[("app", language, source)]);
assert_eq!(edges, ["run -> app:check"], "{language}");
}
} #[test]
fn inline_callbacks_keep_their_owner_and_direct_calls_take_precedence() {
let edges = calls(&[(
"app.tsx",
Tsx,
r#"
function save() {}
function load() {}
function draw() {}
const App = () => {
useEffect(() => items.map(item => draw(item)), []);
return <button onClick={function () { save() }} onBlur={() => load()} />;
}
function DirectFirst() { save(); items.map(() => save()); }
function CallbackFirst() { items.map(() => save()); save(); }
"#,
)]);
assert_eq!(
edges,
[
"App ~> app.tsx:draw",
"App ~> app.tsx:load",
"App ~> app.tsx:save",
"CallbackFirst -> app.tsx:save",
"DirectFirst -> app.tsx:save",
]
);
} #[test]
fn referenced_helpers_and_object_methods_keep_their_enclosing_caller() {
let edges = calls(&[(
"app.tsx",
Tsx,
r#"
function save() {}
function load() {}
function draw() {}
function App() {
const persist = () => save();
function submit() { persist() }
return <button onClick={submit} />;
}
function store() {
return { open() { load() }, refresh() { items.map(() => draw()) } };
}
function Mixed() {
function nested() { save(); draw() }
nested();
save();
items.map(() => draw());
}
"#,
)]);
assert_eq!(
edges,
[
"App => app.tsx:save",
"Mixed -> app.tsx:save",
"Mixed ~> app.tsx:draw",
"store => app.tsx:draw",
"store => app.tsx:load",
]
);
} #[test]
fn generator_can_be_both_a_caller_and_a_target() {
let edges = calls(&[(
"jobs.ts",
TypeScript,
r#"
function read() {}
export async function* jobs() { yield read() }
function run() { return jobs() }
"#,
)]);
assert_eq!(edges, ["jobs -> jobs.ts:read", "run -> jobs.ts:jobs"]);
} #[test]
fn helpers_respect_block_scope_and_recursive_references() {
let edges = calls(&[(
"app.js",
JavaScript,
r#"
function used() {}
function unused() {}
function run() {
first();
function first() { second() }
function second() { used(); first() }
{ function first() { unused() } }
function dead() { unused() }
function never() { dead() }
}
"#,
)]);
assert_eq!(edges, ["run => app.js:used"]);
} #[test]
fn member_calls_still_find_class_methods() {
let edges = calls(&[(
"client.ts",
TypeScript,
"class Client { open() {} run() { this.open() } }",
)]);
assert_eq!(edges, ["run -> client.ts:open"]);
} #[test]
fn callbacks_in_nested_options_belong_to_the_enclosing_caller() {
let edges = calls(&[(
"app.ts",
TypeScript,
r#"
function validate() {}
function equal(value: string) { return value === "" }
function decode() { flatMap(() => attempt({ try: () => validate() })) }
function form() { useForm({ validation: { folders: xs => xs.some(x => equal(x)) } }) }
function idle() { const options = { try: () => validate() } }
"#,
)]);
assert_eq!(edges, ["decode ~> app.ts:validate", "form ~> app.ts:equal"]);
}
‎brahm/tests/milestone03_stage02_dependencies.rs‎
+1
Lines changed: 1 addition & 0 deletions
Original file line number Original file line Diff line number Diff line change
@@ -96,6 +96,7 @@ export default function App() {}

    let wildcard_imp = imports.iter().find(|i| i.raw_path == "path").unwrap();
    let wildcard_imp = imports.iter().find(|i| i.raw_path == "path").unwrap();
    assert_eq!(wildcard_imp.kind, ImportKind::Wildcard);
    assert_eq!(wildcard_imp.kind, ImportKind::Wildcard);
    assert_eq!(wildcard_imp.specifiers[0].local_name(), "path");


    let side_effect_imp = imports
    let side_effect_imp = imports
        .iter()
        .iter()

‎dgrep/src/embed/batch.rs‎
+4
-3
Lines changed: 4 additions & 3 deletions
Original file line number Original file line Diff line number Diff line change
@@ -1,3 +1,4 @@
use crate::info_print;
use super::embedder::FastEmbedder;
use super::embedder::FastEmbedder;
use crate::chunker::Chunk;
use crate::chunker::Chunk;
use anyhow::Result;
use anyhow::Result;
@@ -94,7 +95,7 @@ impl BatchEmbedder {
}
}

        let total = chunks.len();
        let total = chunks.len();
        println!("Embedding {} chunks (batch size: {})...", total, self.batch_size);
        info_print!("Embedding {} chunks (batch size: {})...", total, self.batch_size);


        let start = std::time::Instant::now();
        let start = std::time::Instant::now();
        let mut embedded_chunks = Vec::with_capacity(total);
        let mut embedded_chunks = Vec::with_capacity(total);

@@ -104,7 +105,7 @@ impl BatchEmbedder {
let batch_start = batch_idx _ self.batch_size;
let batch_start = batch_idx _ self.batch_size;
let batch_end = (batch_start + chunk_batch.len()).min(total);
let batch_end = (batch_start + chunk_batch.len()).min(total);

            println!(
            info_print!(
                "   Batch {}/{}: chunks {}-{}",
                "   Batch {}/{}: chunks {}-{}",
                batch_idx + 1,
                batch_idx + 1,
                (total + self.batch_size - 1) / self.batch_size,
                (total + self.batch_size - 1) / self.batch_size,

@@ -128,7 +129,7 @@ impl BatchEmbedder {
}
}

        let elapsed = start.elapsed();
        let elapsed = start.elapsed();
        println!(
        info_print!(
            "✔ Embedded {} chunks in {:.2}s ({:.1} chunks/sec)",
            "✔ Embedded {} chunks in {:.2}s ({:.1} chunks/sec)",
            total,
            total,
            elapsed.as_secs_f32(),
            elapsed.as_secs_f32(),

‎dgrep/src/embed/cache.rs‎
+4
-3
Lines changed: 4 additions & 3 deletions
Original file line number Original file line Diff line number Diff line change
@@ -1,3 +1,4 @@
use crate::info_print;
use super::batch::EmbeddedChunk;
use super::batch::EmbeddedChunk;
use crate::chunker::Chunk;
use crate::chunker::Chunk;
use anyhow::Result;
use anyhow::Result;
@@ -133,7 +134,7 @@ impl CachedBatchEmbedder {
let mut cache_indices = Vec::new();
let mut cache_indices = Vec::new();

        // Check cache first
        // Check cache first
        println!(" Checking cache for {} chunks...", total);
        info_print!(" Checking cache for {} chunks...", total);
        for (idx, chunk) in chunks.iter().enumerate() {
        for (idx, chunk) in chunks.iter().enumerate() {
            if let Some(embedding) = self.cache.get(chunk) {
            if let Some(embedding) = self.cache.get(chunk) {
                embedded_chunks.push(EmbeddedChunk::new(chunk.clone(), embedding));
                embedded_chunks.push(EmbeddedChunk::new(chunk.clone(), embedding));

@@ -146,7 +147,7 @@ impl CachedBatchEmbedder {
let cached_count = embedded_chunks.len();
let cached_count = embedded_chunks.len();
let to_embed_count = chunks_to_embed.len();
let to_embed_count = chunks_to_embed.len();

        println!(
        info_print!(
            "   ✔ Found {} in cache, embedding {} new chunks",
            "   ✔ Found {} in cache, embedding {} new chunks",
            cached_count, to_embed_count
            cached_count, to_embed_count
        );
        );

@@ -167,7 +168,7 @@ impl CachedBatchEmbedder {
// (Note: Current implementation maintains order naturally due to how we build the vec)
// (Note: Current implementation maintains order naturally due to how we build the vec)

        let stats = self.cache.stats();
        let stats = self.cache.stats();
        println!(
        info_print!(
            "Cache stats: {} entries, {:.1}% hit rate",
            "Cache stats: {} entries, {:.1}% hit rate",
            stats.size,
            stats.size,
            stats.hit_rate() * 100.0
            stats.hit_rate() * 100.0

‎dgrep/src/vectordb/store.rs‎
+6
-6
Lines changed: 6 additions & 6 deletions
Original file line number Original file line Diff line number Diff line change
@@ -169,7 +169,7 @@ impl VectorStore {
return Ok(0);
return Ok(0);
}
}

        println!("Inserting {} chunks...", chunks.len());
        info_print!("Inserting {} chunks...", chunks.len());


        let mut wtxn = self.env.write_txn()?;
        let mut wtxn = self.env.write_txn()?;
        let writer = Writer::new(self.vectors, 0, self.dimensions);
        let writer = Writer::new(self.vectors, 0, self.dimensions);

@@ -201,7 +201,7 @@ impl VectorStore {
// Mark as not indexed (need to rebuild index after inserts)
// Mark as not indexed (need to rebuild index after inserts)
self.indexed = false;
self.indexed = false;

        println!("✔ Inserted {} chunks (IDs: {}-{})",
        info_print!("✔ Inserted {} chunks (IDs: {}-{})",
            chunks.len(),
            chunks.len(),
            self.next_id - chunks.len() as u32,
            self.next_id - chunks.len() as u32,
            self.next_id - 1
            self.next_id - 1

@@ -214,7 +214,7 @@ impl VectorStore {
///
///
/// Must be called after inserting chunks and before searching
/// Must be called after inserting chunks and before searching
pub fn build_index(&mut self) -> Result<()> {
pub fn build_index(&mut self) -> Result<()> {
println!(" Building vector index...");
info_print!(" Building vector index...");

        let mut wtxn = self.env.write_txn()?;
        let mut wtxn = self.env.write_txn()?;
        let writer = Writer::new(self.vectors, 0, self.dimensions);
        let writer = Writer::new(self.vectors, 0, self.dimensions);

@@ -226,7 +226,7 @@ impl VectorStore {

        self.indexed = true;
        self.indexed = true;


        println!("✔ Index built successfully");
        info_print!("✔ Index built successfully");
        Ok(())
        Ok(())
    }
    }

@@ -412,7 +412,7 @@ impl VectorStore {

    /// Clear all data from the database
    /// Clear all data from the database
    pub fn clear(&mut self) -> Result<()> {
    pub fn clear(&mut self) -> Result<()> {
        println!("  Clearing database...");
        info_print!("  Clearing database...");


        let mut wtxn = self.env.write_txn()?;
        let mut wtxn = self.env.write_txn()?;

@@ -427,7 +427,7 @@ impl VectorStore {
self.next_id = 0;
self.next_id = 0;
self.indexed = false;
self.indexed = false;

        println!("✔ Database cleared");
        info_print!("✔ Database cleared");
        Ok(())
        Ok(())
    }
    }

‎fila-cli/src/unify/mod.rs‎
+60
-37
Lines changed: 60 additions & 37 deletions
Original file line number Original file line Diff line number Diff line change
@@ -22,7 +22,7 @@ use serde::Serialize;
// `crate::demongrep` wrapper modules imported below (same names).
// `crate::demongrep` wrapper modules imported below (same names).
use ::brahm::architecture::ArchitectureAnalysisBundle;
use ::brahm::architecture::ArchitectureAnalysisBundle;
use ::brahm::graph::{normalize_file_id, ArchitectureGraph, EdgeKind, GraphNode};
use ::brahm::graph::{normalize_file_id, ArchitectureGraph, EdgeKind, GraphNode};
use ::brahm::symbols::{Symbol, SymbolIndex};
use ::brahm::symbols::{Symbol, SymbolIndex, SymbolKind};
use ::demongrep::chunker::Chunk;
use ::demongrep::chunker::Chunk;

use crate::brahm::{self, ScanRequest};
use crate::brahm::{self, ScanRequest};
@@ -108,7 +108,7 @@ pub fn file_node_id(path: &str) -> String {
pub struct Neighbor {
pub struct Neighbor {
/// Symbol name.
/// Symbol name.
pub name: String,
pub name: String,
/// `calls`, `called_by`, or `sibling`.
/// `calls` or `called_by` (optionally suffixed with `_via_callback` or `_via_nested`), or `sibling`.
pub relation: &'static str,
pub relation: &'static str,
/// File the neighbor is declared in, repo-relative.
/// File the neighbor is declared in, repo-relative.
pub path: String,
pub path: String,
@@ -120,6 +120,15 @@ pub struct Neighbor {
pub node_id: String,
pub node_id: String,
}
}

/// One exact name match and its callers, including callbacks and nested functions. #[derive(Debug, Serialize)]
pub struct CallerDefinition {
pub qualified_name: String,
pub path: String,
pub line: usize,
pub callers: Vec<Neighbor>,
}
/// Lightweight reference to a brahm symbol.
/// Lightweight reference to a brahm symbol. #[derive(Debug, Clone, Serialize)] #[derive(Debug, Clone, Serialize)]
pub struct SymbolRef {
pub struct SymbolRef {
@@ -172,9 +181,9 @@ pub struct HitContext {
pub location: Location,
pub location: Location,
/// Innermost symbol the hit overlaps.
/// Innermost symbol the hit overlaps.
pub symbol: SymbolRef,
pub symbol: SymbolRef,
/// Symbols called by the hit's symbol (heuristic `Calls` edges).
/// Symbols called from this symbol or its nested functions.
pub callees: Vec<Neighbor>,
pub callees: Vec<Neighbor>,
/// Symbols that call the hit's symbol (incoming `Calls` edges).
/// Callers of this symbol, including callbacks and nested functions.
pub callers: Vec<Neighbor>,
pub callers: Vec<Neighbor>,
/// Symbols sharing the hit's parent (class/module) or file.
/// Symbols sharing the hit's parent (class/module) or file.
pub siblings: Vec<Neighbor>,
pub siblings: Vec<Neighbor>,
@@ -290,6 +299,24 @@ impl JoinedIndex {
symbol_at(&self.bundle.symbol_index, path, line)
symbol_at(&self.bundle.symbol_index, path, line)
}
}

    /// Keep same-named definitions separate so callers stay tied to their target.
    pub fn callers(&self, name: &str) -> Vec<CallerDefinition> {
        let mut definitions = Vec::new();
        for sym in self.bundle.symbol_index.get_by_name(name) {
            if !matches!(sym.kind, SymbolKind::Function | SymbolKind::Method) {
                continue;
            }
            definitions.push(CallerDefinition {
                qualified_name: sym.qualified_name.clone(),
                path: normalize_rel_path(&sym.file_path.to_string_lossy()),
                line: sym.span.start_line,
                callers: self.call_neighbors(&symbol_node_id(sym), true),
            });
        }
        definitions.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        definitions
    }
    /// Join one search hit with its graph context.
    /// Join one search hit with its graph context.
    pub fn expand_hit(&self, result: &SearchResult) -> ExpandedHit {
    pub fn expand_hit(&self, result: &SearchResult) -> ExpandedHit {
        let location = Location::from_search_result(result);
        let location = Location::from_search_result(result);

@@ -311,8 +338,8 @@ impl JoinedIndex {
let sym = self.symbol_at(&location.path, location.start_line)?;
let sym = self.symbol_at(&location.path, location.start_line)?;
let node_id = symbol_node_id(sym);
let node_id = symbol_node_id(sym);

        let callees = self.call_neighbors(&node_id, false, "calls");
        let callees = self.call_neighbors(&node_id, false);
        let callers = self.call_neighbors(&node_id, true, "called_by");
        let callers = self.call_neighbors(&node_id, true);
        let siblings = self.sibling_neighbors(sym);
        let siblings = self.sibling_neighbors(sym);
        let parent = sym.parent_id.as_deref().and_then(|pid| {
        let parent = sym.parent_id.as_deref().and_then(|pid| {
            self.bundle
            self.bundle

@@ -333,8 +360,8 @@ impl JoinedIndex {
})
})
}
}

    /// Callers (`incoming = true`) or callees of a symbol via `Calls` edges.
    /// Callers (`incoming = true`) or callees, preserving how each call was found.
    fn call_neighbors(&self, node_id: &str, incoming: bool, relation: &'static str) -> Vec<Neighbor> {
    fn call_neighbors(&self, node_id: &str, incoming: bool) -> Vec<Neighbor> {
        let edges = if incoming {
        let edges = if incoming {
            self.bundle.graph.incoming_edges(node_id)
            self.bundle.graph.incoming_edges(node_id)
        } else {
        } else {

@@ -343,12 +370,20 @@ impl JoinedIndex {
let mut out = Vec::new();
let mut out = Vec::new();
let mut seen = HashSet::new();
let mut seen = HashSet::new();
for (node, edge) in edges {
for (node, edge) in edges {
if edge.kind != EdgeKind::Calls || !seen.insert(node.id.clone()) {
let relation = match (edge.kind, incoming) {
continue;
(EdgeKind::Calls, true) => "called*by",
(EdgeKind::Calls, false) => "calls",
(EdgeKind::CallsViaCallback, true) => "called_by_via_callback",
(EdgeKind::CallsViaCallback, false) => "calls_via_callback",
(EdgeKind::CallsViaNested, true) => "called_by_via_nested",
(EdgeKind::CallsViaNested, false) => "calls_via_nested",
* => continue,
};
if seen.insert(&node.id) {
out.push(self.neighbor(node, relation));
}
}
out.push(self.neighbor(node, relation));
}
}
out.sort_by(|a, b| a.node_id.cmp(&b.node_id));
out.sort_by(|a, b| (&a.path, a.line, &a.node_id).cmp(&(&b.path, b.line, &b.node_id)));
out
out
}
}

@@ -484,7 +519,7 @@ pub async fn trace(
include_entry_points: bool,
include_entry_points: bool,
) -> Result<TraceProducts> {
) -> Result<TraceProducts> {
let req = SearchRequest {
let req = SearchRequest {
query: query.to_string(),
path: Some(repo.to_path_buf()),
max_results,
max_results,
..SearchRequest::new(query)
..SearchRequest::new(query)
};
};
@@ -549,31 +584,26 @@ pub async fn trace_from_results(
let Some(node) = graph.get_node(&node_id) else {
let Some(node) = graph.get_node(&node_id) else {
continue;
continue;
};
};
let report = graph.blast_radius(&node_id, depth);
let dependents = graph.dependents_with_depth(&node_id, depth).unwrap_or_default();
merge_node(&mut impacted, 0, node);
let mut direct_dependents = Vec::new();
for &(dependent, distance) in &dependents {
merge_node(&mut impacted, distance, dependent);
if distance == 1 {
direct_dependents.push(impacted_node(dependent, distance));
}
}

        seed_out.push(TraceSeed {
        seed_out.push(TraceSeed {
            origin,
            origin,
            label,
            label,
            node_id: node_id.clone(),
            node_id: node_id.clone(),
            name: node.name.clone(),
            name: node.name.clone(),
            kind: node.kind.to_string(),
            kind: node.kind.to_string(),
            direct_dependents: report
            direct_dependents,
                .as_ref()
            total_impacted: dependents.len(),
                .map(|r| nodes_at(graph, &r.direct_dependents, 1))
                .unwrap_or_default(),
            total_impacted: report.as_ref().map(|r| r.total_impacted_nodes).unwrap_or(0),
        });
        });


        // Impacted closure: the seed plus its transitive dependents.
        merge_node(&mut impacted, 0, node);
        if let Some(r) = &report {
            for id in &r.transitive_dependents {
                if let Some(n) = graph.get_node(id) {
                    merge_node(&mut impacted, 1, n);
                }
            }
        }
        // Dependency closure: BFS over outgoing non-containment edges.
        // Dependency closure: BFS over outgoing non-containment edges.
        let mut frontier = vec![(node_id.clone(), 0usize)];
        let mut frontier = vec![(node_id.clone(), 0usize)];
        let mut visited: HashSet<String> = HashSet::new();
        let mut visited: HashSet<String> = HashSet::new();

@@ -608,13 +638,6 @@ pub async fn trace_from_results(
})
})
}
}

fn nodes_at(graph: &ArchitectureGraph, ids: &[String], depth: usize) -> Vec<ImpactedNode> {
ids.iter()
.filter_map(|id| graph.get_node(id))
.map(|n| impacted_node(n, depth))
.collect()
}
fn impacted_node(node: &GraphNode, depth: usize) -> ImpactedNode {
fn impacted_node(node: &GraphNode, depth: usize) -> ImpactedNode {
ImpactedNode {
ImpactedNode {
node_id: node.id.clone(),
node_id: node.id.clone(),
@@ -761,4 +784,4 @@ mod tests {
context_next: None,
context_next: None,
}
}
}
}
}
}
‎fila-cli/src/main.rs‎
+31
Lines changed: 31 additions & 0 deletions
Original file line number Original file line Diff line number Diff line change
@@ -39,6 +39,9 @@ enum Command {
/// Search an indexed codebase using natural language
/// Search an indexed codebase using natural language
Search(SearchArgs),
Search(SearchArgs),

    /// Find callers by name, including callbacks and nested functions
    Callers(CallersArgs),
    /// Build or update the semantic index for a repository
    /// Build or update the semantic index for a repository
    Index(IndexArgs),
    Index(IndexArgs),

@@ -211,6 +214,20 @@ struct TraceArgs {
entry_points: bool,
entry_points: bool,
}
}

#[derive(Args, Debug)]
struct CallersArgs {
/// Exact function or method name
name: String,
/// Repository to analyze (defaults to the current directory) #[arg(long)]
path: Option<PathBuf>,
/// Output format; json emits exactly one machine-readable document #[arg(short, long, value_enum, default_value = "text")]
format: OutputFormat,
} #[derive(Args, Debug)] #[derive(Args, Debug)]
struct ModelArgs {
struct ModelArgs { #[command(subcommand)] #[command(subcommand)]
@@ -286,15 +303,19 @@ async fn run(cli: Cli) -> Result<()> {
Command::Index(a) => a.format,
Command::Index(a) => a.format,
Command::Report(a) => a.format,
Command::Report(a) => a.format,
Command::Trace(a) => a.format,
Command::Trace(a) => a.format,
Command::Callers(a) => a.format,
Command::Model(a) => a.format,
Command::Model(a) => a.format,
};
};
init_logging(cli.verbose, cli.quiet, format);
init_logging(cli.verbose, cli.quiet, format);
// dgrep prints progress to stdout; keep it out of quiet runs and JSON documents.
::demongrep::output::set_quiet(cli.quiet || format == OutputFormat::Json);

    match cli.command {
    match cli.command {
        Command::Search(args) => run_search(&args).await,
        Command::Search(args) => run_search(&args).await,
        Command::Index(args) => run_index(&args).await,
        Command::Index(args) => run_index(&args).await,
        Command::Report(args) => run_report(&args).await,
        Command::Report(args) => run_report(&args).await,
        Command::Trace(args) => run_trace(&args).await,
        Command::Trace(args) => run_trace(&args).await,
        Command::Callers(args) => run_callers(&args).await,
        Command::Model(args) => run_model(&args),
        Command::Model(args) => run_model(&args),
    }
    }

}
}
@@ -364,6 +385,16 @@ async fn run_trace(args: &TraceArgs) -> Result<()> {
}
}
}
}

async fn run_callers(args: &CallersArgs) -> Result<()> {
let repo = args.path.as_deref().unwrap_or_else(|| Path::new("."));
let index = unify::JoinedIndex::load(repo).await?;
let definitions = index.callers(&args.name);
match args.format {
OutputFormat::Json => render::callers_json(&args.name, &definitions),
OutputFormat::Text => render::callers_text(&args.name, &definitions),
}
}
fn run_model(args: &ModelArgs) -> Result<()> {
fn run_model(args: &ModelArgs) -> Result<()> {
let format = args.format;
let format = args.format;
match args.action() {
match args.action() {
‎fila-cli/src/render.rs‎
+43
-3
Lines changed: 43 additions & 3 deletions
Original file line number Original file line Diff line number Diff line change
@@ -17,7 +17,7 @@ use serde_json::{Map, Value};

use crate::demongrep::{IndexProducts, SearchProducts, StatsProducts};
use crate::demongrep::{IndexProducts, SearchProducts, StatsProducts};
use crate::model::{ModelEntry, ModelKind};
use crate::model::{ModelEntry, ModelKind};
use crate::unify::{ExpandedHit, TraceProducts};
use crate::unify::{CallerDefinition, ExpandedHit, Neighbor, TraceProducts};
use demongrep::SearchResult;
use demongrep::SearchResult;

/// Schema version of every `fila --format json` document.
/// Schema version of every `fila --format json` document.
@@ -275,11 +275,11 @@ pub fn expanded*search_text(hits: &[ExpandedHit], show_scores: bool) -> Result<(
ctx.symbol.qualified_name, ctx.symbol.kind, ctx.symbol.blast_radius
ctx.symbol.qualified_name, ctx.symbol.kind, ctx.symbol.blast_radius
));
));
if !ctx.callers.is_empty() {
if !ctx.callers.is_empty() {
let names: Vec<*> = ctx.callers.iter().map(|n| n.name.as*str()).collect();
let names: Vec<*> = ctx.callers.iter().map(call*label).collect();
out.push_str(&format!(" Called by: {}\n", names.join(", ")));
out.push_str(&format!(" Called by: {}\n", names.join(", ")));
}
}
if !ctx.callees.is_empty() {
if !ctx.callees.is_empty() {
let names: Vec<*> = ctx.callees.iter().map(|n| n.name.as*str()).collect();
let names: Vec<*> = ctx.callees.iter().map(call_label).collect();
out.push_str(&format!(" Calls: {}\n", names.join(", ")));
out.push_str(&format!(" Calls: {}\n", names.join(", ")));
}
}
if !ctx.siblings.is_empty() {
if !ctx.siblings.is_empty() {
@@ -308,6 +308,46 @@ pub fn trace_json_value(products: &TraceProducts) -> Result<Value> {
Ok(prepend_schema_version(serde_json::to_value(products)?))
Ok(prepend_schema_version(serde_json::to_value(products)?))
}
}

fn call*label(neighbor: &Neighbor) -> String {
match neighbor.relation {
"called_by_via_callback" | "calls_via_callback" => format!("{} (via callback)", neighbor.name),
"called_by_via_nested" | "calls_via_nested" => format!("{} (via nested function)", neighbor.name),
* => neighbor.name.clone(),
}
}
pub fn callers*json_value(name: &str, definitions: &[CallerDefinition]) -> Result<Value> {
Ok(versioned([
("name", Value::from(name)),
("definitions", serde_json::to_value(definitions)?),
]))
}
pub fn callers_json(name: &str, definitions: &[CallerDefinition]) -> Result<()> {
write_json(&callers_json_value(name, definitions)?)
}
pub fn callers_text(name: &str, definitions: &[CallerDefinition]) -> Result<()> {
let mut out = io::stdout().lock();
if definitions.is_empty() {
writeln!(out, "No function or method named `{name}` found.")?;
}
for def in definitions {
writeln!(out, "{}:{} {}", def.path, def.line, def.qualified_name)?;
if def.callers.is_empty() {
writeln!(out, " (no callers found)")?;
}
for caller in &def.callers {
write!(out, " {}", caller.path)?;
if let Some(line) = caller.line {
write!(out, ":{line}")?;
}
writeln!(out, " {}", call_label(caller))?;
}
}
Ok(())
}
// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// Model documents (`fila model`)
// Model documents (`fila model`)
// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
‎fila-cli/tests/callers.rs‎
+127
Lines changed: 127 additions & 0 deletions
Original file line number Diff line number Diff line change
@@ -0,0 +1,127 @@
mod hermetic;
use std::process::Command;
fn callers(repo: &std::path::Path, args: &[&str]) -> String {
let output = Command::new(env!("CARGO_BIN_EXE_fila"))
.arg("callers")
.args(args)
.arg("--path")
.arg(repo)
.output()
.unwrap();
assert!(
output.status.success(),
"{}",
String::from_utf8_lossy(&output.stderr)
);
String::from_utf8(output.stdout).unwrap()
} #[test]
fn callers_needs_no_index_and_distinguishes_missing_from_unused() {
let \_iso = hermetic::isolate();
let repo = tempfile::tempdir().unwrap();
std::fs::write(
repo.path().join("a.ts"),
"function check() {}\nfunction login() { check() }",
)
.unwrap();
std::fs::write(repo.path().join("b.ts"), "function check() {}").unwrap();
let run = |args: &[&str]| callers(repo.path(), args);
let json = run(&["check", "--format", "json"]);
let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
let defs = doc["definitions"].as_array().unwrap();
assert_eq!(defs.len(), 2);
assert_eq!(defs[0]["path"], "a.ts");
assert_eq!(defs[0]["callers"][0]["name"], "login");
assert_eq!(defs[0]["callers"][0]["line"], 2);
assert_eq!(defs[1]["path"], "b.ts");
assert!(defs[1]["callers"].as_array().unwrap().is_empty());
assert!(run(&["check"]).contains("a.ts:2 login"));
assert!(run(&["missing"]).contains("No function or method"));
} #[test]
fn callbacks_include_imported_functions_but_skip_unrelated_names() {
let \_iso = hermetic::isolate();
let repo = tempfile::tempdir().unwrap();
let run = |args: &[&str]| callers(repo.path(), args);
std::fs::write(
repo.path().join("app.tsx"),
"export function save() {}\nfunction App() { return <button onClick={() => save()} /> }",
)
.unwrap();
let callback: serde_json::Value =
serde_json::from_str(&run(&["save", "--format", "json"])).unwrap();
assert_eq!(
callback["definitions"][0]["callers"][0]["relation"],
"called_by_via_callback"
);
assert!(run(&["save"]).contains("app.tsx:2 App (via callback)"));
std::fs::write(
repo.path().join("actions.ts"),
"export function review() {}",
)
.unwrap();
std::fs::write(
repo.path().join("panel.tsx"),
r#"import { useState } from "react";
import { save } from "./app";
function Panel() {
const [open, review] = useState(false);
return <button onClick={() => { review(!open); save(); }} />;
}"#,
)
.unwrap();
assert!(run(&["review"]).contains("(no callers found)"));
assert!(run(&["save"]).contains("Panel (via callback)"));
} #[test]
fn nested_callers_have_a_distinct_relation_and_label() {
let \_iso = hermetic::isolate();
let repo = tempfile::tempdir().unwrap();
std::fs::write(
repo.path().join("app.js"),
"function target() {}\nfunction outer() { function inner() { target() } inner() }",
)
.unwrap();
let result = callers(repo.path(), &["target", "--format", "json"]);
let doc: serde_json::Value = serde_json::from_str(&result).unwrap();
assert_eq!(
doc["definitions"][0]["callers"][0]["relation"],
"called_by_via_nested"
);
assert!(callers(repo.path(), &["target"]).contains("outer (via nested function)"));
} #[test]
fn member_calls_need_an_imported_namespace_to_match_a_free_function() {
let \_iso = hermetic::isolate();
let repo = tempfile::tempdir().unwrap();
std::fs::write(repo.path().join("api.ts"), "export function serve() {}").unwrap();
std::fs::write(repo.path().join("other.ts"), "export const port = 3000").unwrap();
std::fs::write(
repo.path().join("app.ts"),
r#"import * as api from "./api";
import * as other from "./other";
import { serve } from "./api";
function direct() { serve() }
function qualified() { api.serve() }
function unrelated(server: Server) { server.serve() }
function differentModule() { other.serve() }"#,
)
.unwrap();
let out = callers(repo.path(), &["serve", "--format", "json"]);
let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
let names: Vec<*> = doc["definitions"][0]["callers"]
.as_array()
.unwrap()
.iter()
.map(|n| n["name"].as_str().unwrap())
.collect();
assert_eq!(names, ["direct", "qualified"]);
}
‎fila-cli/tests/contract.rs‎
+16
Lines changed: 16 additions & 0 deletions
Original file line number Original file line Diff line number Diff line change
@@ -404,6 +404,22 @@ fn report_summary_omits_absent_architecture() {
);
);
}
}

#[test]
fn callers_document_pins_key_sets() {
let definition = fila_cli::unify::CallerDefinition {
qualified_name: "Header".into(),
path: "src/Header.jsx".into(),
line: 3,
callers: vec![neighbor()],
};
let doc = render::callers_json_value("Header", &[definition]).unwrap();
assert_single_line_document(&doc);
assert_doc_keys(&doc, &["name", "definitions"]);
let def = &doc["definitions"][0];
assert_keys(def, &["qualified_name", "path", "line", "callers"]);
assert_keys(&def["callers"][0], &["name", "relation", "path", "line", "kind", "node_id"]);
}
// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// trace
// trace
// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
‎fila-cli/tests/json_stdout.rs‎
+49
Lines changed: 49 additions & 0 deletions
Original file line number Diff line number Diff line change
@@ -0,0 +1,49 @@
//! `--format json` stdout must hold exactly one JSON document, even when a
//! command opens the index and dgrep logs progress.
mod hermetic;
/// Opening the store needs LMDB, which the dev sandbox denies (see `ml` in Cargo.toml). #[cfg(feature = "ml")] #[test]
fn report_json_with_index_is_one_document() {
let \_iso = hermetic::isolate();
let repo = tempfile::tempdir().unwrap();
let repo = repo.path().canonicalize().unwrap();
std::fs::write(repo.join("lib.rs"), "fn main() {}\n").unwrap();
demongrep::VectorStore::new(&demongrep::paths::local_db_path(&repo), 384).unwrap();
let output = std::process::Command::new(env!("CARGO_BIN_EXE_fila"))
.args(["report", "--format", "json"])
.arg(&repo)
.output()
.unwrap();
assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
let stdout = String::from_utf8(output.stdout).unwrap();
let doc: serde_json::Value = serde_json::from_str(&stdout)
.unwrap_or_else(|err| panic!("stdout is not one JSON document ({err}):\n{stdout}"));
assert!(!doc["index"].is_null(), "report should include index stats: {doc}");
}
/// A first index embeds and inserts chunks, which logs from paths the store-open test never reaches.
/// Downloads the default model (~24 MB) into the hermetic cache. #[cfg(feature = "ml")] #[test]
fn first_index_json_is_one_document() {
let \_iso = hermetic::isolate();
let repo = tempfile::tempdir().unwrap();
let repo = repo.path().canonicalize().unwrap();
std::fs::write(repo.join("lib.rs"), "fn hello() {}\n").unwrap();
let fila = || std::process::Command::new(env!("CARGO_BIN_EXE_fila"));
assert!(fila().args(["model", "download"]).status().unwrap().success());
let output = fila().args(["index", "--format", "json"]).arg(&repo).output().unwrap();
assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
let stdout = String::from_utf8(output.stdout).unwrap();
let doc: serde_json::Value = serde_json::from_str(&stdout)
.unwrap_or_else(|err| panic!("stdout is not one JSON document ({err}):\n{stdout}"));
assert_eq!(doc["files_indexed"], 1, "{doc}");
}
‎fila-cli/tests/unify.rs‎
+25
-17
Lines changed: 25 additions & 17 deletions
Original file line number Original file line Diff line number Diff line change
@@ -214,29 +214,37 @@ async fn trace_from_results_seeds_and_traverses() {
assert_eq!(seed.name, "process_batch");
assert_eq!(seed.name, "process_batch");
assert!(seed.node_id.starts_with("sym:"));
assert!(seed.node_id.starts_with("sym:"));

    // worker/src/main.rs calls process_batch(), so the blast radius must
    assert_eq!(seed.total_impacted, 1);
    // include at least one dependent.
    assert_eq!(seed.direct_dependents[0].name, "main");
    assert!(
    assert!(products
        seed.total_impacted >= 1,
        .impacted
        "expected dependents of process_batch, got {}",
        .iter()
        seed.total_impacted
        .any(|n| n.name == "main" && n.depth == 1));
    );
    assert!(!products.impacted.is_empty());

}
}

#[tokio::test] #[tokio::test]
async fn trace_depth_limits_traversal() {
async fn trace_depth_limits_traversal() {
let \_iso = hermetic::isolate();
let \_iso = hermetic::isolate();
let repo = fixture_dir("fixture_d_mixed");
let repo = tempfile::tempdir().unwrap();
let results = vec![hit("worker/src/processor.rs", 1, 4)];
std::fs::write(
repo.path().join("auth.ts"),
let shallow =
"function validate() {}\nfunction login() { validate() }\nfunction submit() { login() }",
unify::trace_from_results(&repo, "q", &results, Some(0), false).await.unwrap();
)
let deep = unify::trace_from_results(&repo, "q", &results, None, false).await.unwrap();
.unwrap();
let results = [hit("auth.ts", 0, 1)];
let shallow = unify::trace_from_results(repo.path(), "q", &results, Some(1), false)
.await
.unwrap();
let deep = unify::trace_from_results(repo.path(), "q", &results, None, false)
.await
.unwrap();

    // depth 0 still reports the seed; the closure may be larger when unbounded.
    assert_eq!(shallow.impacted.len(), 2);
    assert_eq!(shallow.seeds.len(), 1);
    assert_eq!(deep.impacted.len(), 3);
    assert!(deep.seeds.len() >= shallow.seeds.len());
    assert!(deep
        .impacted
        .iter()
        .any(|n| n.name == "submit" && n.depth == 2));

}
}

#[tokio::test] #[tokio::test]
‎README.md‎
+30
-8
Lines changed: 30 additions & 8 deletions

Original file line number Original file line Diff line number Diff line change
@@ -33,7 +33,9 @@ cargo build --release

`fila` standalone app will be in `/target/release` folder

To find callers, run `fila callers <name>` in a repository. This scans source files without a model or index.
For semantic search, indexing and tracing, download the embedding model (~24MB):

```sh
fila model download minilm-l6-q   # or any model from `fila model list`
@@ -45,7 +47,7 @@ Optionally, download the reranking model (~150MB):
fila model download reranker-jina-turbo # default
```

**Only the `fila model download` command connects online.**

Though its faster and more reliable to use `fila model`, the models can also be found here:

@@ -62,12 +64,13 @@ filament ultralight code analysis
Usage: fila [OPTIONS] <COMMAND>

Commands:
search Search an indexed codebase using natural language
callers Find callers by name, including callbacks and nested functions
index Build or update the semantic index for a repository
report Repository report: structure, architecture graph, and index statistics
trace Trace blast radius / dependencies using natural-language search
model List, download, and inspect embedding/reranker models
help Print this message or the help of the given subcommand(s)

Options:
-v, --verbose Verbose diagnostic logging on stderr
@@ -76,6 +79,25 @@ Options:
-V, --version Print version

````

### Find callers
```sh
fila callers validatePassword
fila callers process_batch --path brahm/fixtures/fixture_d_mixed --format json
````

Each result lists a definition and its callers with declaration lines. In JavaScript and TypeScript, the label tells you where the call appears.
| Text label | JSON relation | Example |
| --- | --- | --- |
| No label | `called_by` | The function calls `save()` directly. |
| `(via callback)` | `called_by_via_callback` | An inline callback such as `onClick={() => save()}` or `run({ onDone: () => save() })` contains the call. |
| `(via nested function)` | `called_by_via_nested` | A local helper referenced by the function or a method on an object it creates contains the call. |
Each caller appears once. Direct calls take priority, followed by inline callbacks. These links show where the code lives. They do not guarantee that a helper or callback runs.
Filament matches by name. In JS/TS files with static import bindings, a bare call like `save()` only matches a function in another file if `save` is imported. A call like `api.save()` looks for a method unless `api` is a namespace import (`import * as api from "./api"`). In that case, Filament looks for a directly exported function in the resolved module. Renamed imports, re-exports, dynamic calls and methods on different types can still produce missing or incorrect matches.

## Components
