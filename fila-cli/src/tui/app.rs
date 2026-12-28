//! Ratatui app: terminal guard + event loop for the trace accordion.
//!
//! Raw terminal is restored on every exit path via a `Drop` guard. Key handling
//! is bounded: j/k or arrows move, Space/Tab toggle the selected section, q/Esc
//! quit, g/G jump top/bottom. All structures are finite (from the query).

use std::io::{self, stdout};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand as _;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::tui::Accordion;

/// The interactive application state.
pub struct App {
    /// The accordion model.
    pub accordion: Accordion,
    /// Index of the currently selected list item.
    pub selected: usize,
}

impl App {
    pub fn new(accordion: Accordion) -> Self {
        Self {
            accordion,
            selected: 0,
        }
    }

    /// Run the event loop on the given terminal, restoring it on exit.
    pub fn run(mut self, mut terminal: Terminal<CrosstermBackend<std::io::Stdout>>) -> io::Result<()> {
        let tick_rate = Duration::from_millis(250);
        let mut last_tick = Instant::now();

        loop {
            terminal.draw(|f| crate::tui::view::render(f, &self))?;

            let timeout = tick_rate.saturating_sub(last_tick.elapsed());
            if event::poll(timeout).unwrap_or(false) {
                if let Event::Key(key) = event::read().unwrap() {
                    if key.kind == KeyEventKind::Press && self.handle_key(key) {
                        break;
                    }
                }
            }

            if last_tick.elapsed() >= tick_rate {
                last_tick = Instant::now();
            }
        }

        Ok(())
    }

    /// Returns `true` when the loop should quit.
    fn handle_key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => true,
            KeyCode::Char('j') | KeyCode::Down => {
                let n = list_item_count(&self.accordion);
                self.selected = (self.selected + 1).min(n.saturating_sub(1));
                false
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.selected = self.selected.saturating_sub(1);
                false
            }
            KeyCode::Char(' ') | KeyCode::Tab => {
                self.toggle_selected();
                false
            }
            KeyCode::Char('g') => {
                self.selected = 0;
                false
            }
            KeyCode::Char('G') => {
                let n = list_item_count(&self.accordion);
                self.selected = n.saturating_sub(1);
                false
            }
            _ => false,
        }
    }

    fn toggle_selected(&mut self) {
        let sections = section_index_map(&self.accordion);
        if let Some((section_idx, _)) = sections.get(self.selected) {
            self.accordion.sections[*section_idx].collapsed =
                !self.accordion.sections[*section_idx].collapsed;
        }
    }
}

/// Map list item index -> (accordion section index, entry offset within it).
fn section_index_map(acc: &Accordion) -> Vec<(usize, Option<usize>)> {
    let mut out = Vec::new();
    for (si, section) in acc.sections.iter().enumerate() {
        out.push((si, None)); // the section header itself
        if !section.collapsed {
            for ei in 0..section.entries.len() {
                out.push((si, Some(ei)));
            }
        }
    }
    out
}

fn list_item_count(acc: &Accordion) -> usize {
    section_index_map(acc).len()
}

/// Terminal guard: enters alternate screen + raw mode, restores on drop.
pub struct TerminalGuard;

impl TerminalGuard {
    pub fn new() -> io::Result<(Self, Terminal<CrosstermBackend<std::io::Stdout>>)> {
        stdout().execute(EnterAlternateScreen)?;
        terminal::enable_raw_mode()?;
        let backend = CrosstermBackend::new(stdout());
        let terminal = Terminal::new(backend)?;
        Ok((Self, terminal))
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = stdout().execute(LeaveAlternateScreen);
    }
}
