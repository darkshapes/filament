//! Interactive trace accordion: pure model + view.
//!
//! Builds one collapsible section per depth per direction
//! (`Required by · depth 1`, `Depends on · depth 2`, ...). A section starts
//! collapsed iff its entry count exceeds 20; expanded otherwise. Seeds render
//! as an always-visible header list. Rendering mirrors
//! `crate::render::write_trace_section` info content but without the 20-entry
//! cap — the viewport scrolls over all entries.

pub mod app;
pub mod view;

use crate::unify::{ImpactedNode, TraceProducts, TraceSeed};

#[cfg(test)]
use crate::unify::ViaEdge;

/// One collapsible section: a single depth within a single direction.
#[derive(Debug, Clone)]
pub struct Section {
    /// Human title, e.g. `Required by · depth 1`.
    pub title: String,
    /// Which traversal direction this section shows.
    pub direction: Direction,
    /// Traversal depth (0 = a seed, 1 = direct dependent/dependency, ...).
    pub depth: usize,
    /// Whether the section is currently collapsed.
    pub collapsed: bool,
    /// The entries in this section, in `unify` ordering.
    pub entries: Vec<ImpactedNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    RequiredBy,
    DependsOn,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Direction::RequiredBy => "Required by",
            Direction::DependsOn => "Depends on",
        }
    }
}

/// The full accordion model built from `TraceProducts`.
#[derive(Debug, Clone, Default)]
pub struct Accordion {
    pub query: String,
    pub seeds: Vec<TraceSeed>,
    pub sections: Vec<Section>,
}

impl Accordion {
    /// Build the model from trace products. Sections are ordered: all
    /// `Required by` depths ascending, then all `Depends on` depths ascending.
    /// Empty depths are skipped. A section starts collapsed iff it holds more
    /// than 20 entries.
    pub fn from_products(products: &TraceProducts) -> Self {
        let mut sections = Vec::new();

        let mut by_depth: Vec<(Direction, usize, Vec<&ImpactedNode>)> = Vec::new();
        for direction in [Direction::RequiredBy, Direction::DependsOn] {
            let nodes = match direction {
                Direction::RequiredBy => &products.required_by,
                Direction::DependsOn => &products.depends_on,
            };
            let mut grouped: std::collections::BTreeMap<usize, Vec<&ImpactedNode>> =
                std::collections::BTreeMap::new();
            for node in nodes {
                grouped.entry(node.depth).or_default().push(node);
            }
            for (depth, entries) in grouped {
                by_depth.push((direction, depth, entries));
            }
        }

        for (direction, depth, entries) in by_depth {
            let title = format!("{} · depth {}", direction.label(), depth);
            let collapsed = entries.len() > 20;
            sections.push(Section {
                title,
                direction,
                depth,
                collapsed,
                entries: entries.into_iter().cloned().collect(),
            });
        }

        Self {
            query: products.query.clone(),
            seeds: products.seeds.clone(),
            sections,
        }
    }

    /// The total number of entries across all sections.
    pub fn total_entries(&self) -> usize {
        self.sections.iter().map(|s| s.entries.len()).sum()
    }
}

/// One rendered line: the info content shown for a node entry.
#[derive(Debug, Clone)]
pub struct EntryLine {
    /// The `┌──kind:depth name [path]` tree fragment.
    pub tree: String,
    /// Whether this line opens a new kind group (`┌──`) or continues one (`├──`).
    pub is_group_start: bool,
}

impl EntryLine {
    /// Render one `ImpactedNode` into its tree line, mirroring
    /// `crate::render::write_trace_section` but without any entry cap.
    pub fn for_node<'a>(node: &'a ImpactedNode, prev: Option<(&'a str, usize)>) -> (String, Option<(&'a str, usize)>) {
        let result = match node.path.as_deref() {
            Some(p) => format!("{} [{}]", node.name, p),
            None => node.name.clone(),
        };
        if node.via.is_empty() {
            let line = format!("  {} (depth:{})", result, node.depth);
            return (line, None);
        }
        let mut out = String::new();
        let mut next_prev = prev;
        for edge in &node.via {
            let marker = if next_prev == Some((edge.kind.as_str(), edge.depth)) {
                "├──"
            } else {
                "┌──"
            };
            out.push_str(&format!(
                "{marker}{}:depth {} {}\n",
                edge.kind, edge.depth, result
            ));
            next_prev = Some((edge.kind.as_str(), edge.depth));
        }
        (out, next_prev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, depth: usize, via: Vec<(&str, usize)>) -> ImpactedNode {
        ImpactedNode {
            node_id: format!("sym:{name}"),
            name: name.to_string(),
            kind: "function".to_string(),
            path: Some(format!("src/{name}.rs")),
            depth,
            via: via
                .into_iter()
                .map(|(kind, d)| ViaEdge {
                    kind: kind.to_string(),
                    depth: d,
                })
                .collect(),
        }
    }

    #[test]
    fn groups_by_depth_per_direction_ascending() {
        let products = TraceProducts {
            query: "q".into(),
            seeds: vec![],
            required_by: vec![
                node("a", 1, vec![]),
                node("c", 2, vec![]),
                node("b", 1, vec![]),
            ],
            depends_on: vec![node("d", 3, vec![])],
        };
        let acc = Accordion::from_products(&products);
        let titles: Vec<String> = acc.sections.iter().map(|s| s.title.clone()).collect();
        assert_eq!(
            titles,
            vec![
                "Required by · depth 1",
                "Required by · depth 2",
                "Depends on · depth 3",
            ]
        );
        assert_eq!(acc.sections[0].entries[0].name, "a");
        assert_eq!(acc.sections[0].entries[1].name, "b");
    }

    #[test]
    fn skips_empty_depths() {
        let products = TraceProducts {
            query: "q".into(),
            seeds: vec![],
            required_by: vec![],
            depends_on: vec![],
        };
        let acc = Accordion::from_products(&products);
        assert!(acc.sections.is_empty());
    }

    #[test]
    fn collapse_rule_is_more_than_20() {
        let products = TraceProducts {
            query: "q".into(),
            seeds: vec![],
            required_by: (0..21).map(|i| node(&format!("n{i}"), 1, vec![])).collect(),
            depends_on: vec![],
        };
        let acc = Accordion::from_products(&products);
        assert!(acc.sections[0].collapsed, "21 entries must start collapsed");

        let products = TraceProducts {
            query: "q".into(),
            seeds: vec![],
            required_by: (0..20).map(|i| node(&format!("n{i}"), 1, vec![])).collect(),
            depends_on: vec![],
        };
        let acc = Accordion::from_products(&products);
        assert!(!acc.sections[0].collapsed, "20 entries must start expanded");
    }

    #[test]
    fn entry_line_mirrors_render_tree() {
        let node = node("App", 1, vec![("calls", 1), ("calls", 1), ("imports", 2)]);
        let (line, _) = EntryLine::for_node(&node, None);
        assert!(line.contains("┌──calls:depth 1 App [src/App.rs]"));
        assert!(line.contains("├──calls:depth 1 App [src/App.rs]"));
        assert!(line.contains("┌──imports:depth 2 App [src/App.rs]"));
    }

    #[test]
    fn seedless_node_renders_bare() {
        let mut node = node("App", 0, vec![]);
        node.path = None;
        let (line, _) = EntryLine::for_node(&node, None);
        assert_eq!(line, "  App (depth:0)");
    }
}
