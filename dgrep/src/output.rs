//! Output control for quiet mode and verbose mode.
//!
//! Two process-wide flags, written once at startup by the embedding CLI
//! (`fila-cli/src/main.rs`) and read throughout `dgrep` via [`is_quiet`],
//! [`is_verbose`], and the `info_print!` macro. See [`set_quiet`] for the
//! contract and its limits.

use std::sync::atomic::{AtomicBool, Ordering};

/// Global quiet mode flag
static QUIET_MODE: AtomicBool = AtomicBool::new(false);

/// Global verbose mode flag (kept separate from quiet mode)
static VERBOSE_MODE: AtomicBool = AtomicBool::new(false);

/// Enable quiet mode (suppresses informational output).
///
/// Process-wide state. The embedding CLI must call this exactly once at startup,
/// before any dgrep work begins; there is no per-call override. An embedder that
/// needs several output policies at once (concurrent tasks, or a host process with
/// its own verbosity) cannot use these flags — it needs a policy value threaded
/// through the entry points instead.
pub fn set_quiet(quiet: bool) {
    QUIET_MODE.store(quiet, Ordering::SeqCst);
}

/// Check if quiet mode is enabled
pub fn is_quiet() -> bool {
    QUIET_MODE.load(Ordering::SeqCst)
}

/// Enable verbose mode (outputs detailed progress output).
///
/// Process-wide state, single startup write — same as
/// [`set_quiet`]. Independent of quiet: verbose suppresses the progress bar
/// (`embed::progress`) but does not suppress `info_print!` output.
pub fn set_verbose(verbose: bool) {
    VERBOSE_MODE.store(verbose, Ordering::SeqCst);
}

/// Check if verbose mode is enabled
pub fn is_verbose() -> bool {
    VERBOSE_MODE.load(Ordering::SeqCst)
}

/// Print a message only if not in quiet mode
#[macro_export]
macro_rules! info_print {
    ($($arg:tt)*) => {
        if !$crate::output::is_quiet() {
            println!($($arg)*);
        }
    };
}

#[cfg(test)]
mod tests {
    // One test: the flags are global, so set/get must not race with siblings.
    #[test]
    fn output_flags_round_trip() {
        assert!(!super::is_quiet());
        super::set_quiet(true);
        assert!(super::is_quiet());
        super::set_quiet(false);
        assert!(!super::is_quiet());

        assert!(!super::is_verbose());
        super::set_verbose(true);
        assert!(super::is_verbose());
        super::set_verbose(false);
        assert!(!super::is_verbose());
    }
}
