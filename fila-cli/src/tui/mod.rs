//! Interactive accordion view for trace results.
//!
//! [`Accordion`] is pure logic: it groups `TraceProducts` entries by depth into
//! collapsible sections (collapsed by default when a section holds more than
//! [`COLLAPSE_THRESHOLD`] entries). `app` owns the terminal event loop, `view`
//! renders the model.

pub mod app;
pub mod view;

use crate::unify::{ImpactedNode, TraceProducts};

/// Sections with more entries than this start collapsed.
pub const COLLAPSE_THRESHOLD: usize = 20;

/// Which traversal direction a section came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    RequiredBy,
    DependsOn,
}

impl Direction {
    /// Section title fragment: what breaks if the seeds change / what the seeds need.
    pub fn label(self) -> &'static str {
        match self {
            Direction::RequiredBy => "Required by",
            Direction::DependsOn => "Depends on",
        }
    }
}

/// One collapsible section: all entries at one depth in one direction.
#[derive(Debug, Clone)]
pub struct Section {
    pub direction: Direction,
    pub depth: usize,
    /// True when entries are hidden; entries with no via kinds count as one line.
    pub collapsed: bool,
    pub entries: Vec<ImpactedNode>,
}

impl Section {
    /// Rendered line count when expanded (one per via kind, minimum one).
    pub fn expanded_lines(&self) -> usize {
        self.entries.iter().map(|n| n.via.len().max(1)).sum()
    }

    /// `title [N]` for collapsed sections, `title` otherwise.
    pub fn title(&self) -> String {
        let head = format!("{} · depth {}", self.direction.label(), self.depth);
        if self.collapsed {
            format!("{head} [{}]", self.entries.len())
        } else {
            head
        }
    }
}

/// The full browsable model: seed summaries plus per-direction depth sections.
#[derive(Debug, Clone)]
pub struct Accordion {
    pub query: String,
    /// Seed summary lines, always visible.
    pub seed_lines: Vec<String>,
    /// Sections in ascending depth: `Required by` depths first, then `Depends on`.
    pub sections: Vec<Section>,
}

fn sections_for(direction: Direction, nodes: &[ImpactedNode]) -> Vec<Section> {
    let mut by_depth: Vec<(usize, Vec<ImpactedNode>)> = Vec::new();
    for node in nodes {
        match by_depth.iter_mut().find(|(d, _)| *d == node.depth) {
            Some((_, entries)) => entries.push(node.clone()),
            None => by_depth.push((node.depth, vec![node.clone()])),
        }
    }
    by_depth
        .into_iter()
        .map(|(depth, entries)| Section {
            direction,
            depth,
            collapsed: entries.len() > COLLAPSE_THRESHOLD,
            entries,
        })
        .collect()
}

/// Group trace products into the accordion model.
pub fn build(products: &TraceProducts) -> Accordion {
    let mut seed_lines = Vec::with_capacity(products.seeds.len());
    for seed in &products.seeds {
        seed_lines.push(format!(
            "[{}] {} ({}) — {} direct dependent(s), {} impacted total",
            seed.origin,
            seed.name,
            seed.kind,
            seed.direct_dependents.len(),
            seed.total_impacted
        ));
    }
    let mut sections = sections_for(Direction::RequiredBy, &products.required_by);
    sections.extend(sections_for(Direction::DependsOn, &products.depends_on));
    Accordion {
        query: products.query.clone(),
        seed_lines,
        sections,
    }
}

/// One addressable row: a section header or one entry line inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Header(usize),
    Entry { section: usize, line: usize },
}

/// Cursor and toggle state over an [`Accordion`].
#[derive(Debug, Clone)]
pub struct Cursor {
    pub row: Row,
}

impl Cursor {
    /// Cursor parked on the first header, or the only row when there are no sections.
    pub fn new(accordion: &Accordion) -> Self {
        let row = if accordion.sections.is_empty() {
            Row::Entry {
                section: 0,
                line: 0,
            }
        } else {
            Row::Header(0)
        };
        Self { row }
    }

    /// Total addressable rows; zero when the accordion is empty.
    pub fn row_count(&self, accordion: &Accordion) -> usize {
        let mut count = accordion.sections.len();
        for section in &accordion.sections {
            if !section.collapsed {
                count += section.expanded_lines();
            }
        }
        count
    }

    /// Move down `step` rows (negative = up), clamped to the addressable range.
    pub fn move_by(&mut self, accordion: &Accordion, step: isize) {
        let count = self.row_count(accordion);
        if count == 0 {
            return;
        }
        let current = self.index(accordion);
        let next = (current as isize)
            .saturating_add(step)
            .clamp(0, count as isize - 1) as usize;
        self.row = self.row_at(accordion, next);
    }

    /// Park on the first row.
    pub fn go_top(&mut self, accordion: &Accordion) {
        self.move_by(accordion, isize::MIN);
    }

    /// Park on the last row.
    pub fn go_bottom(&mut self, accordion: &Accordion) {
        self.move_by(accordion, isize::MAX);
    }

    /// Toggle the section under the cursor; the cursor stays put.
    pub fn toggle(&mut self, accordion: &mut Accordion) {
        if let Row::Header(i) = self.row {
            if let Some(section) = accordion.sections.get_mut(i) {
                section.collapsed = !section.collapsed;
            }
        }
    }

    /// 0-based index of the cursor row in addressable order.
    fn index(&self, accordion: &Accordion) -> usize {
        let mut index = 0;
        for (i, section) in accordion.sections.iter().enumerate() {
            if self.row == Row::Header(i) {
                return index;
            }
            index += 1;
            if !section.collapsed {
                for line in 0..section.expanded_lines() {
                    if self.row == (Row::Entry { section: i, line }) {
                        return index;
                    }
                    index += 1;
                }
            }
        }
        index.saturating_sub(1)
    }

    /// Addressable index `n` mapped back to a row.
    fn row_at(&self, accordion: &Accordion, n: usize) -> Row {
        let mut index = 0;
        for (i, section) in accordion.sections.iter().enumerate() {
            if n == index {
                return Row::Header(i);
            }
            index += 1;
            if !section.collapsed {
                for line in 0..section.expanded_lines() {
                    if n == index {
                        return Row::Entry { section: i, line };
                    }
                    index += 1;
                }
            }
        }
        Row::Entry {
            section: accordion.sections.len().saturating_sub(1),
            line: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unify::{ImpactedNode, TraceSeed, ViaEdge};

    fn node(name: &str, depth: usize, via: usize) -> ImpactedNode {
        ImpactedNode {
            node_id: format!("{name}-{depth}-{via}"),
            name: name.to_string(),
            kind: "function".into(),
            path: Some(format!("{name}.rs")),
            depth,
            via: (0..via)
                .map(|i| ViaEdge {
                    kind: format!("kind{i}"),
                    depth,
                })
                .collect(),
        }
    }

    fn products(required: Vec<ImpactedNode>, depends: Vec<ImpactedNode>) -> TraceProducts {
        TraceProducts {
            query: "q".into(),
            seeds: vec![TraceSeed {
                origin: "search",
                label: "l".into(),
                node_id: "seed".into(),
                name: "seed".into(),
                kind: "function".into(),
                direct_dependents: vec![],
                total_impacted: required.len() + depends.len(),
            }],
            required_by: required,
            depends_on: depends,
        }
    }

    #[test]
    fn groups_by_depth_per_direction() {
        let acc = build(&products(
            vec![node("a", 1, 1), node("b", 2, 1), node("c", 1, 0)],
            vec![node("d", 1, 1)],
        ));
        let titles: Vec<_> = acc.sections.iter().map(|s| s.title()).collect();
        assert_eq!(
            titles,
            [
                "Required by · depth 1",
                "Required by · depth 2",
                "Depends on · depth 1"
            ]
        );
    }

    #[test]
    fn collapse_rule_threshold() {
        let many: Vec<_> = (0..=COLLAPSE_THRESHOLD)
            .map(|i| node(&format!("n{i}"), 1, 1))
            .collect();
        let acc = build(&products(many, vec![]));
        assert!(acc.sections[0].collapsed, "21 entries collapse");

        let few: Vec<_> = (0..COLLAPSE_THRESHOLD)
            .map(|i| node(&format!("n{i}"), 1, 1))
            .collect();
        let acc = build(&products(few, vec![]));
        assert!(!acc.sections[0].collapsed, "20 entries stay open");
    }

    #[test]
    fn expanded_lines_counts_via_kinds() {
        let acc = build(&products(vec![node("a", 1, 2), node("b", 1, 0)], vec![]));
        assert_eq!(acc.sections[0].expanded_lines(), 3);
    }

    #[test]
    fn cursor_moves_and_clamps() {
        let acc = build(&products(vec![node("a", 1, 1), node("b", 1, 1)], vec![]));
        let mut cur = Cursor::new(&acc);
        assert_eq!(cur.row, Row::Header(0));
        cur.move_by(&acc, 1);
        assert_eq!(
            cur.row,
            Row::Entry {
                section: 0,
                line: 0
            }
        );
        cur.move_by(&acc, 1);
        assert_eq!(
            cur.row,
            Row::Entry {
                section: 0,
                line: 1
            }
        );
        cur.move_by(&acc, -100);
        assert_eq!(cur.row, Row::Header(0));
        cur.go_bottom(&acc);
        assert_eq!(
            cur.row,
            Row::Entry {
                section: 0,
                line: 1
            }
        );
    }

    #[test]
    fn toggle_hides_and_restores_rows() {
        let mut acc = build(&products(vec![node("a", 1, 1), node("b", 1, 1)], vec![]));
        let mut cur = Cursor::new(&acc);
        assert_eq!(cur.row_count(&acc), 3);
        cur.toggle(&mut acc);
        assert!(acc.sections[0].collapsed);
        assert_eq!(cur.row_count(&acc), 1);
        assert_eq!(cur.row, Row::Header(0));
        assert_eq!(acc.sections[0].title(), "Required by · depth 1 [2]");
        cur.toggle(&mut acc);
        assert!(!acc.sections[0].collapsed);
        assert_eq!(cur.row_count(&acc), 3);
    }

    #[test]
    fn empty_accordion_has_no_rows() {
        let acc = build(&TraceProducts {
            query: "q".into(),
            seeds: vec![],
            required_by: vec![],
            depends_on: vec![],
        });
        let mut cur = Cursor::new(&acc);
        assert_eq!(cur.row_count(&acc), 0);
        cur.move_by(&acc, 5);
    }
}
