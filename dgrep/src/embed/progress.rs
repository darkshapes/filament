//! Single stationary progress bar shared by index phases.
//!
//! The bar is installed by the phase owner (chunking or embedding) and
//! suppressed entirely in quiet, verbose, or non-TTY runs.

use std::io::IsTerminal;
use std::sync::{Mutex, OnceLock};

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

use crate::output::{is_quiet, is_verbose};

/// Bar template shared by all progress phases.
pub const TEMPLATE: &str = "[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} {msg}";

static ACTIVE: OnceLock<Mutex<Option<ProgressBar>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<ProgressBar>> {
    ACTIVE.get_or_init(|| Mutex::new(None))
}

/// Install the progress bar; `None` when quiet, verbose, or stdout is not a TTY.
pub fn start(total: u64) -> Option<()> {
    start_with(
        is_quiet(),
        is_verbose(),
        std::io::stdout().is_terminal(),
        total,
    )
}

/// Gate + install, with the gates injected so tests do not race on globals.
fn start_with(quiet: bool, verbose: bool, stdout_is_tty: bool, total: u64) -> Option<()> {
    if quiet || verbose || !stdout_is_tty {
        return None;
    }
    // Clear any leftover bar from a previous phase so bars never overlap.
    stop();
    // Draw to stdout explicitly: the TTY gate above checks stdout, and stray
    // draws elsewhere would desync the rendered line from the bar's position.
    let pb = ProgressBar::with_draw_target(Some(total), ProgressDrawTarget::stdout());
    pb.set_style(
        ProgressStyle::default_bar()
            .template(TEMPLATE)
            .expect("valid progress template")
            .progress_chars("█▓▒░ "),
    );
    *slot().lock().expect("progress slot poisoned") = Some(pb);
    Some(())
}

/// Set the installed bar to an absolute position; no-op when no bar is installed.
/// Callers pass their own work counter, so the bar cannot drift from progress.
pub fn set_position(pos: u64) {
    if let Some(pb) = bar() {
        pb.set_position(pos);
    }
}

/// Update the bar's message; no-op when no bar is installed.
pub fn set_message(msg: impl Into<std::borrow::Cow<'static, str>>) {
    if let Some(pb) = bar() {
        pb.set_message(msg.into());
    }
}

/// Finish the bar with a final message; no-op when no bar is installed.
pub fn finish(msg: impl Into<std::borrow::Cow<'static, str>>) {
    if let Some(pb) = bar() {
        pb.finish_with_message(msg.into());
    }
}

/// Clear the slot so a later phase can install its own bar.
pub fn stop() {
    let taken = slot().lock().expect("progress slot poisoned").take();
    if let Some(pb) = taken {
        pb.finish_and_clear();
    }
}

fn bar() -> Option<ProgressBar> {
    slot().lock().expect("progress slot poisoned").clone()
}

/// True when no bar is installed. Test-only: verifies owners clear the slot.
#[cfg(test)]
pub fn slot_is_empty_for_test() -> bool {
    slot().lock().expect("progress slot poisoned").is_none()
}

/// Test-only accessor into the installed slot, mirroring `slot_is_empty_for_test`.
#[cfg(test)]
pub fn slot_state_for_test() -> Option<()> {
    slot()
        .lock()
        .expect("progress slot poisoned")
        .as_ref()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_gated_on_quiet_verbose_and_tty() {
        stop();
        assert!(start_with(true, false, true, 10).is_none()); // quiet
        assert!(start_with(false, true, true, 10).is_none()); // verbose
        assert!(start_with(false, false, false, 10).is_none()); // non-TTY
        assert!(slot_state_for_test().is_none());

        assert!(start_with(false, false, true, 10).is_some());
        set_position(1);
        set_message("working");
        finish("done");
        stop();
        assert!(slot_state_for_test().is_none());
    }

    #[test]
    fn operations_are_safe_without_a_bar() {
        stop();
        set_position(1);
        set_message("ignored");
        finish("ignored");
        stop();
        assert!(slot_state_for_test().is_none());
    }
}
