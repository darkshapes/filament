//! Terminal event loop for `fila trace --interactive`.
//!
//! [`TerminalGuard`] restores the terminal on every exit path (including panics
//! and error returns) via `Drop`.

use std::io;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};

use super::{build, view, Accordion, Cursor};
use crate::unify::TraceProducts;

/// Owns raw-mode + alternate-screen state; restores both on drop.
pub struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<io::Stdout>>,
}

impl TerminalGuard {
    pub fn new() -> Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        crossterm::execute!(stdout, EnterAlternateScreen)?;
        let terminal = Terminal::new(CrosstermBackend::new(stdout))?;
        Ok(Self { terminal })
    }

    pub fn terminal(&mut self) -> &mut Terminal<CrosstermBackend<io::Stdout>> {
        &mut self.terminal
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = crossterm::execute!(io::stdout(), LeaveAlternateScreen);
    }
}

/// Handle one key; `false` means quit.
fn handle_key(key: KeyCode, accordion: &mut Accordion, cursor: &mut Cursor) -> bool {
    if key == KeyCode::Char('q') || key == KeyCode::Esc {
        return false;
    }
    match key {
        KeyCode::Char('j') | KeyCode::Down => cursor.move_by(accordion, 1),
        KeyCode::Char('k') | KeyCode::Up => cursor.move_by(accordion, -1),
        KeyCode::Char('g') => cursor.go_top(accordion),
        KeyCode::Char('G') => cursor.go_bottom(accordion),
        KeyCode::Char(' ') | KeyCode::Tab => cursor.toggle(accordion),
        _ => {}
    };
    true
}

/// Run the interactive accordion until the user quits.
pub fn run(products: TraceProducts) -> Result<()> {
    let mut accordion = build(&products);
    let mut cursor = Cursor::new(&accordion);
    let mut guard = TerminalGuard::new()?;
    loop {
        guard.terminal().draw(|f| {
            view::draw(f.area(), f.buffer_mut(), &accordion, &cursor);
        })?;
        if !event::poll(std::time::Duration::from_millis(250))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Press && !handle_key(key.code, &mut accordion, &mut cursor) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::{build, Cursor};
    use crate::unify::{ImpactedNode, TraceProducts};

    fn two_sections() -> (Accordion, Cursor) {
        let node = |name: &str, depth: usize| ImpactedNode {
            node_id: name.into(),
            name: name.into(),
            kind: "function".into(),
            path: None,
            depth,
            via: vec![],
        };
        let products = TraceProducts {
            query: "q".into(),
            seeds: vec![],
            required_by: vec![node("a", 1), node("b", 2)],
            depends_on: vec![],
        };
        let acc = build(&products);
        let cur = Cursor::new(&acc);
        (acc, cur)
    }

    #[test]
    fn q_and_esc_quit() {
        let (mut acc, mut cur) = two_sections();
        assert!(!handle_key(KeyCode::Char('q'), &mut acc, &mut cur));
        assert!(!handle_key(KeyCode::Esc, &mut acc, &mut cur));
    }

    #[test]
    fn navigation_and_toggle() {
        let (mut acc, mut cur) = two_sections();
        assert_eq!(cur.row, super::super::Row::Header(0));
        assert!(handle_key(KeyCode::Char('j'), &mut acc, &mut cur));
        // j steps onto section 0's first entry (expanded section has entry rows)
        assert_eq!(
            cur.row,
            super::super::Row::Entry {
                section: 0,
                line: 0
            }
        );
        assert!(handle_key(KeyCode::Char('j'), &mut acc, &mut cur));
        assert_eq!(cur.row, super::super::Row::Header(1));
        // section 1 holds one entry, so it starts expanded; space collapses it
        assert!(!acc.sections[1].collapsed);
        assert!(handle_key(KeyCode::Char(' '), &mut acc, &mut cur));
        assert!(acc.sections[1].collapsed);
        assert!(handle_key(KeyCode::Char('G'), &mut acc, &mut cur));
        assert_eq!(
            cur.row,
            super::super::Row::Header(1),
            "collapsed sections offer only their header row"
        );
        assert!(handle_key(KeyCode::Char('z'), &mut acc, &mut cur));
    }
}
