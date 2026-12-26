//! Shared helpers for extracting declared inheritance base names.

use fila_syntax::Node;

use crate::parser::ParsedSource;

/// Max descendant depth when walking heritage field nodes.
const MAX_BASE_WALK_DEPTH: usize = 3;

/// Walk heritage field nodes, collecting simple-name base declarations.
/// Skips subtrees whose kind is in `skip_kinds` (e.g. generic arguments).
pub fn collect_field_names(
    parsed: &ParsedSource,
    field_nodes: &[Option<Node<'_>>],
    leaf_kinds: &[&str],
    skip_kinds: &[&str],
) -> Vec<String> {
    let mut names = Vec::new();
    // Stack entries: (node, depth); explicit stack, no recursion.
    let mut stack: Vec<(Node<'_>, usize)> = field_nodes
        .iter()
        .filter_map(|n| *n)
        .map(|n| (n, 0))
        .collect();
    while let Some((node, depth)) = stack.pop() {
        if depth > MAX_BASE_WALK_DEPTH {
            continue;
        }
        let kind = node.kind();
        if leaf_kinds.contains(&kind) {
            let text = parsed.node_text(&node).trim().to_string();
            if !text.is_empty() {
                names.push(text);
            }
            continue;
        }
        if skip_kinds.contains(&kind) {
            continue;
        }
        // Push children in reverse so pops come out in source order.
        for i in (0..node.child_count()).rev() {
            if let Some(child) = node.child(i) {
                stack.push((child, depth + 1));
            }
        }
    }
    names
}

/// Deduplicate preserving first-occurrence order.
pub fn dedup_keep_order(names: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        if seen.insert(name.clone()) {
            out.push(name);
        }
    }
    out
}
