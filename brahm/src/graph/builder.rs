//! Assembly and construction of the architecture graph from parsed code, symbols, dependencies, and structure.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use tree_sitter::Node;

use super::engine::ArchitectureGraph;
use super::types::{EdgeKind, GraphEdge, GraphNode, NodeKind};
use crate::dependencies::{DependencyAnalysisResult, ImportKind};
use crate::parser::{ParsedSource, SupportedLanguage};
use crate::structure::analyzer::ApplicationStructureResult;
use crate::symbols::types::{Symbol, SymbolKind, Visibility};
use crate::symbols::SymbolIndex;

/// Builder responsible for converting static analysis findings into an interconnected architecture graph.
#[derive(Debug, Default, Clone)]
pub struct GraphBuilder;

impl GraphBuilder {
    /// Create a new graph builder.
    pub fn new() -> Self {
        Self
    }

    /// Construct a complete architecture graph from all analysis phases.
    pub fn build(
        &self,
        parsed_files: &[ParsedSource],
        symbol_index: &SymbolIndex,
        dependency_results: &DependencyAnalysisResult,
        structure_results: &ApplicationStructureResult,
    ) -> ArchitectureGraph {
        let mut graph = ArchitectureGraph::new();

        // 1. Add File nodes
        for parsed in parsed_files {
            if let Some(path) = &parsed.path {
                let file_id = normalize_file_id(path);
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_string();

                let mut node = GraphNode::new(&file_id, file_name, NodeKind::File)
                    .with_file_path(path.clone());
                node.metadata
                    .insert("language".to_string(), parsed.language.name().to_string());
                graph.add_node(node);
            }
        }

        // 2. Add External Package nodes and File -> Package Import edges
        for pkg_name in &dependency_results.unique_external_packages {
            let pkg_id = format!("pkg:{}", pkg_name);
            let mut pkg_node = GraphNode::new(&pkg_id, pkg_name, NodeKind::ExternalPackage);
            pkg_node
                .metadata
                .insert("package_name".to_string(), pkg_name.clone());
            graph.add_node(pkg_node);
        }

        // Add internal file-to-file import edges
        for (src_file, targets) in &dependency_results.internal_dependencies {
            let src_file_id = normalize_file_id(src_file);
            if !graph.contains_node(&src_file_id) {
                let file_name = src_file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_string();
                graph.add_node(
                    GraphNode::new(&src_file_id, file_name, NodeKind::File)
                        .with_file_path(src_file.clone()),
                );
            }

            for tgt_file in targets {
                let tgt_file_id = normalize_file_id(tgt_file);
                if !graph.contains_node(&tgt_file_id) {
                    let file_name = tgt_file
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("unknown")
                        .to_string();
                    graph.add_node(
                        GraphNode::new(&tgt_file_id, file_name, NodeKind::File)
                            .with_file_path(tgt_file.clone()),
                    );
                }
                graph.add_edge(
                    &src_file_id,
                    &tgt_file_id,
                    GraphEdge::new(EdgeKind::Imports),
                );
            }
        }

        // Add external package import edges
        for (src_file, packages) in &dependency_results.external_dependencies {
            let src_file_id = normalize_file_id(src_file);
            if !graph.contains_node(&src_file_id) {
                let file_name = src_file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_string();
                graph.add_node(
                    GraphNode::new(&src_file_id, file_name, NodeKind::File)
                        .with_file_path(src_file.clone()),
                );
            }

            for pkg_name in packages {
                let pkg_id = format!("pkg:{}", pkg_name);
                if !graph.contains_node(&pkg_id) {
                    let pkg_node = GraphNode::new(&pkg_id, pkg_name, NodeKind::ExternalPackage);
                    graph.add_node(pkg_node);
                }
                graph.add_edge(&src_file_id, &pkg_id, GraphEdge::new(EdgeKind::Imports));
            }
        }

        // 3. Add Symbol nodes and File -> Symbol Containment edges
        let mut symbol_name_to_ids: HashMap<String, Vec<String>> = HashMap::new();

        for sym in symbol_index.iter() {
            let sym_id = format!("sym:{}", sym.id);
            let kind = match sym.kind {
                SymbolKind::Function => NodeKind::Function,
                SymbolKind::Method => NodeKind::Method,
                SymbolKind::Class => NodeKind::Class,
                SymbolKind::Interface => NodeKind::Interface,
                SymbolKind::Struct => NodeKind::Struct,
                SymbolKind::Enum => NodeKind::Enum,
                SymbolKind::Module => NodeKind::Module,
                _ => NodeKind::Struct,
            };

            let mut node =
                GraphNode::new(&sym_id, &sym.name, kind).with_file_path(sym.file_path.clone());
            node.metadata
                .insert("visibility".to_string(), format!("{:?}", sym.visibility));
            if let Some(sig) = &sym.signature {
                node.metadata.insert("signature".to_string(), sig.clone());
            }
            graph.add_node(node);

            symbol_name_to_ids
                .entry(sym.name.clone())
                .or_default()
                .push(sym_id.clone());

            // Connect File -> Symbol
            let file_id = normalize_file_id(&sym.file_path);
            if graph.contains_node(&file_id) {
                graph.add_edge(&file_id, &sym_id, GraphEdge::new(EdgeKind::Contains));
            }

            // Connect Parent Symbol -> Child Symbol (e.g. Class -> Method)
            if let Some(parent_id) = &sym.parent_id {
                let parent_sym_id = format!("sym:{}", parent_id);
                graph.add_edge(&parent_sym_id, &sym_id, GraphEdge::new(EdgeKind::Contains));
            }
        }

        // 4. Add API Routes and Route -> Handler / File connections
        for route in &structure_results.routes {
            let route_id = format!("route:{}:{}", route.method, route.path_pattern);
            let mut route_node = GraphNode::new(
                &route_id,
                format!("{} {}", route.method, route.path_pattern),
                NodeKind::ApiRoute,
            )
            .with_file_path(route.file_path.clone());
            route_node
                .metadata
                .insert("method".to_string(), format!("{:?}", route.method));
            route_node
                .metadata
                .insert("path_pattern".to_string(), route.path_pattern.clone());
            route_node
                .metadata
                .insert("framework".to_string(), route.framework.clone());
            graph.add_node(route_node);

            // Connect File -> Route
            let file_id = normalize_file_id(&route.file_path);
            if graph.contains_node(&file_id) {
                graph.add_edge(&file_id, &route_id, GraphEdge::new(EdgeKind::Contains));
            }

            // Connect Route -> Handler function
            if let Some(handler_name) = &route.handler_name {
                if let Some(sym_ids) = symbol_name_to_ids.get(handler_name) {
                    for sym_id in sym_ids {
                        graph.add_edge(&route_id, sym_id, GraphEdge::new(EdgeKind::RoutesTo));
                    }
                }
            }
        }

        // 5. Add Data Models and File -> Model connections
        for model in &structure_results.data_models {
            let model_id = format!("model:{}", model.name);
            let mut model_node = GraphNode::new(&model_id, &model.name, NodeKind::DataModel)
                .with_file_path(model.file_path.clone());
            model_node
                .metadata
                .insert("kind".to_string(), format!("{:?}", model.kind));
            model_node
                .metadata
                .insert("framework".to_string(), model.framework_or_orm.clone());
            graph.add_node(model_node);

            // Connect File -> Model
            let file_id = normalize_file_id(&model.file_path);
            if graph.contains_node(&file_id) {
                graph.add_edge(&file_id, &model_id, GraphEdge::new(EdgeKind::Contains));
            }
        }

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
            let Some(path) = parsed.file_path() else {
                continue;
            };
            let spans: HashMap<_, _> = symbol_index
                .get_by_file(path)
                .into_iter()
                .filter(|sym| matches!(sym.kind, SymbolKind::Function | SymbolKind::Method))
                .map(|sym| (sym.span.start_byte..sym.span.end_byte, sym))
                .collect();
            if spans.is_empty() {
                continue;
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
                }
                if let Some((sym, _)) = owner {
                    if let Some(body) = helpers.referenced_body(parsed, node) {
                        stack.push((body, Some((sym, EdgeKind::CallsViaNested))));
                    }
                }
                let mut cursor = node.walk();
                stack.extend(node.named_children(&mut cursor).map(|child| (child, owner)));

                let (Some((caller, kind)), Some(target)) = (owner, call_target(node)) else {
                    continue;
                };
                let Some(name) = callable_identifier(target, parsed) else {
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
                } else {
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

// Index each JS block before descending so references can precede declarations.
// Only follow used helpers, once per body, even in mutually recursive code.
#[derive(Default)]
struct LocalHelpers<'a> {
    by_name: HashMap<&'a str, Vec<(Node<'a>, Node<'a>)>>,
    visited: HashSet<usize>,
}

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
                _ => {}
            }
        }
    }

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
fn is_inline_callback(mut node: Node<'_>) -> bool {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "arguments" | "jsx_expression" => return true,
            "pair" if parent.child_by_field_name("value") == Some(node) => node = parent,
            "object"
            | "parenthesized_expression"
            | "as_expression"
            | "satisfies_expression"
            | "type_assertion"
            | "non_null_expression"
            | "ternary_expression"
            | "binary_expression" => node = parent,
            _ => break,
        }
    }
    false
}

// A present but ambiguous name must also block fallback to a different scope.
fn unique_callables<'a>(
    symbols: impl Iterator<Item = &'a Symbol>,
) -> HashMap<&'a str, Option<&'a Symbol>> {
    let mut names = HashMap::new();
    for sym in symbols {
        if matches!(sym.kind, SymbolKind::Function | SymbolKind::Method) {
            names
                .entry(sym.name.as_str())
                .and_modify(|value| *value = None)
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

fn call_target(node: Node<'_>) -> Option<Node<'_>> {
    let mut target = match node.kind() {
        "call_expression" | "call" => node.child_by_field_name("function")?,
        "method_invocation" => node.child_by_field_name("name")?,
        _ => return None,
    };
    while target.kind() == "parenthesized_expression" {
        target = target.named_child(0)?;
    }
    Some(target)
}

fn callable_identifier<'a>(node: Node<'_>, parsed: &'a ParsedSource) -> Option<&'a str> {
    match node.kind() {
        "identifier"
        | "field_identifier"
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
        _ => None,
    }
}

/// Helper function to create consistent normalized file IDs across OS platforms.
pub fn normalize_file_id(path: &Path) -> String {
    let norm = path.to_string_lossy().replace('\\', "/");
    format!("file:{}", norm)
}
