//! Ratatui view for the trace accordion.
//!
//! Renders the `Accordion` model as one collapsible section per depth per
//! direction, mirroring `crate::render::write_trace_section` info content
//! without the 20-entry cap. The viewport scrolls over all entries.

use crate::tui::{app::App, EntryLine};
use ratatui::layout::{Constraint, Direction as LayoutDirection, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

/// Header shown above the accordion list.
const HEADER_LINES: usize = 5; // "Trace", "=", "Query: ...", "Via: ...", blank

/// Render the accordion into `frame`.
pub fn render(frame: &mut Frame, app: &App) {
    let acc = &app.accordion;

    let chunks = Layout::default()
        .direction(LayoutDirection::Vertical)
        .constraints([
            Constraint::Length(HEADER_LINES as u16),
            Constraint::Min(1),
        ])
        .split(frame.area());

    render_header(frame, chunks[0], acc);
    render_list(frame, chunks[1], app);
}

/// The "Trace" banner, query line, and `Via:` line.
fn render_header(frame: &mut Frame, area: ratatui::layout::Rect, acc: &crate::tui::Accordion) {
    let mut text = String::new();
    text.push_str("Trace\n");
    text.push_str(&format!("Query: \"{}\"\n\n", acc.query));
    let via = acc
        .sections
        .iter()
        .map(|s| s.title.as_str())
        .collect::<Vec<_>>()
        .join("   ");
    if !via.is_empty() {
        text.push_str(&format!("Via: {via}\n"));
    }
    let paragraph = Paragraph::new(text)
        .block(Block::default().borders(Borders::ALL).title("fila trace --interactive"))
        .wrap(Wrap { trim: false });
    frame.render_widget(paragraph, area);
}

/// Build the flat list of items from the accordion, collapsing sections that
/// are currently collapsed. Returns the items plus a map from list index to
/// (section index, entry offset within it) for toggle handling.
#[allow(clippy::elidable_lifetime_names)]
#[allow(mismatched_lifetime_syntaxes)]
fn list_items(acc: &crate::tui::Accordion) -> (Vec<ListItem>, Vec<(usize, Option<usize>)>) {
    let mut items: Vec<ListItem> = Vec::new();
    let mut index_map: Vec<(usize, Option<usize>)> = Vec::new();

    for (si, section) in acc.sections.iter().enumerate() {
        let marker = if section.collapsed { "▸" } else { "▾" };
        let style = Style::default().add_modifier(Modifier::BOLD);
        items.push(ListItem::new(format!("{marker} {}", section.title)).style(style));
        index_map.push((si, None));

        if !section.collapsed {
            let mut prev: Option<(&str, usize)> = None;
            for (ei, node) in section.entries.iter().enumerate() {
                let (line, _next) = EntryLine::for_node(node, prev);
                prev = _next;
                for part in line.split('\n') {
                    if !part.is_empty() {
                        items.push(ListItem::new(format!("  {part}")));
                    }
                }
                index_map.push((si, Some(ei)));
            }
        }
    }

    if items.is_empty() {
        items.push(ListItem::new("No seeds resolved to graph nodes."));
        index_map.push((0, None));
    }

    (items, index_map)
}

/// The accordion list with a highlight on the selected item.
fn render_list(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let acc = &app.accordion;
    let (items, _index_map) = list_items(acc);

    let mut state = ListState::default();
    let selected = app.selected.min(items.len().saturating_sub(1));
    state.select(Some(selected));

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Sections (j/k move, Space/Tab toggle, q quit)"),
        )
        .style(Style::default().fg(Color::White))
        .highlight_style(Style::default().bg(Color::DarkGray).add_modifier(Modifier::BOLD));

    frame.render_stateful_widget(list, area, &mut state);
}
