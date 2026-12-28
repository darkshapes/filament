//! Ratatui rendering of the trace accordion.
//!
//! Pure function of `(accordion, cursor)`; the event loop lives in [`super::app`].

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, StatefulWidget, Widget},
};

use super::{Accordion, Cursor, Row};

const HEADER: Style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
const SELECTED: Style = Style::new().bg(Color::DarkGray);
const MUTED: Style = Style::new().fg(Color::DarkGray);

/// One rendered line, tagged with the cursor row it belongs to (if any).
struct LineWithRow {
    line: Line<'static>,
    row: Option<Row>,
}

fn push_section(out: &mut Vec<LineWithRow>, accordion: &Accordion, cursor: &Cursor, i: usize) {
    let section = &accordion.sections[i];
    let selected = cursor.row == Row::Header(i);
    let marker = if section.collapsed { "[+] " } else { "[-] " };
    let style = if selected {
        HEADER.patch(SELECTED)
    } else {
        HEADER
    };
    out.push(LineWithRow {
        line: Line::styled(format!("{marker}{}", section.title()), style),
        row: Some(Row::Header(i)),
    });
    if section.collapsed {
        return;
    }
    let mut line = 0;
    for node in &section.entries {
        let result = match node.path.as_deref() {
            Some(p) => format!("{} [{}]", node.name, p),
            None => node.name.clone(),
        };
        if node.via.is_empty() {
            out.push(entry_line(&result, None, i, line, selected));
            line += 1;
            continue;
        }
        for edge in &node.via {
            out.push(entry_line(
                &result,
                Some((&edge.kind, edge.depth)),
                i,
                line,
                selected,
            ));
        }
        line += 1;
    }
}

fn entry_line(
    result: &str,
    via: Option<(&str, usize)>,
    section: usize,
    line: usize,
    selected: bool,
) -> LineWithRow {
    let text = match via {
        Some((kind, depth)) => format!("    {kind}:depth {depth} {result}"),
        None => format!("    (depth:0) {result}"),
    };
    let style = if selected { SELECTED } else { MUTED };
    LineWithRow {
        line: Line::styled(text, style),
        row: Some(Row::Entry { section, line }),
    }
}

/// Build the full scrollable line list for the accordion.
fn lines(accordion: &Accordion, cursor: &Cursor) -> Vec<LineWithRow> {
    let mut out = vec![LineWithRow {
        line: Line::from(vec![
            Span::styled("Query: ", HEADER),
            Span::raw(accordion.query.clone()),
        ]),
        row: None,
    }];
    for seed in &accordion.seed_lines {
        out.push(LineWithRow {
            line: Line::from(format!("  {seed}")),
            row: None,
        });
    }
    out.push(LineWithRow {
        line: Line::from(""),
        row: None,
    });
    for i in 0..accordion.sections.len() {
        push_section(&mut out, accordion, cursor, i);
    }
    out
}

/// Draw the accordion inside a titled border; the cursor row is scrolled into view.
pub fn draw(area: Rect, buf: &mut Buffer, accordion: &Accordion, cursor: &Cursor) {
    let block = Block::default().title(" fila trace ").borders(Borders::ALL);
    let inner = block.inner(area);
    block.render(area, buf);

    let all = lines(accordion, cursor);
    let cursor_line = all.iter().position(|l| l.row == Some(cursor.row));
    let visible = inner.height as usize;
    let start = cursor_line
        .map(|c| c.saturating_sub(visible.saturating_sub(1)))
        .unwrap_or(0);
    let items: Vec<ListItem> = all[start..]
        .iter()
        .take(visible)
        .map(|l| ListItem::new(l.line.clone()))
        .collect();
    let selected = cursor_line
        .and_then(|c| c.checked_sub(start))
        .map(|i| i.min(items.len().saturating_sub(1)));
    let mut state = ListState::default();
    state.select(selected);
    StatefulWidget::render(
        List::new(items).highlight_style(SELECTED),
        inner,
        buf,
        &mut state,
    );
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::tui::{build, Cursor};
    use crate::unify::{ImpactedNode, TraceProducts};

    fn node(name: &str, depth: usize) -> ImpactedNode {
        ImpactedNode {
            node_id: name.into(),
            name: name.into(),
            kind: "function".into(),
            path: Some(format!("{name}.rs")),
            depth,
            via: vec![],
        }
    }

    fn sample(count: usize) -> Accordion {
        let nodes: Vec<_> = (0..count).map(|i| node(&format!("fn{i}"), 1)).collect();
        build(&TraceProducts {
            query: "auth".into(),
            seeds: vec![],
            required_by: nodes,
            depends_on: vec![],
        })
    }

    fn text(buf: &Buffer) -> String {
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn collapsed_section_hides_entries_and_shows_count() {
        let mut acc = sample(25);
        acc.sections[0].collapsed = true;
        let cur = Cursor::new(&acc);
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 10));
        draw(buf.area, &mut buf, &acc, &cur);
        let out = text(&buf);
        assert!(out.contains("Required by · depth 1 [25]"));
        assert!(!out.contains("fn0"));
    }

    #[test]
    fn expanded_section_lists_entries() {
        let acc = sample(3);
        let cur = Cursor::new(&acc);
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 10));
        draw(buf.area, &mut buf, &acc, &cur);
        let out = text(&buf);
        assert!(out.contains("[-] Required by · depth 1"));
        assert!(out.contains("fn0"));
        assert!(out.contains("fn2"));
    }

    #[test]
    fn cursor_scrolling_keeps_row_visible() {
        let mut acc = sample(60);
        let mut cur = Cursor::new(&acc);
        // go_bottom parks on the header (only addressable row while collapsed);
        // expand it so entry rows exist, then park on the last one.
        cur.go_bottom(&acc);
        cur.toggle(&mut acc);
        cur.go_bottom(&acc);
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, 6));
        draw(buf.area, &mut buf, &acc, &cur);
        let out = text(&buf);
        assert!(
            out.contains("fn59"),
            "last entry visible after go_bottom:\n{out}"
        );
    }

    #[test]
    fn draws_in_test_backend_without_panic() {
        let acc = sample(25);
        let mut cur = Cursor::new(&acc);
        cur.move_by(&acc, 2);
        let mut term = ratatui::Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| draw(f.area(), f.buffer_mut(), &acc, &cur))
            .unwrap();
    }
}
