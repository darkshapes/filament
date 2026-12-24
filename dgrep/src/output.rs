//! Output control for quiet mode and JSON output
//!
//! Provides a global quiet mode flag to suppress non-essential output.
//! Provides a separate verbose mode flag for detailed progress output.

use std::sync::atomic::{AtomicBool, Ordering};

/// Global quiet mode flag
static QUIET_MODE: AtomicBool = AtomicBool::new(false);

/// Global verbose mode flag (kept separate from quiet mode)
static VERBOSE_MODE: AtomicBool = AtomicBool::new(false);

/// Enable quiet mode (suppresses informational output)
pub fn set_quiet(quiet: bool) {
    QUIET_MODE.store(quiet, Ordering::SeqCst);
}

/// Check if quiet mode is enabled
pub fn is_quiet() -> bool {
    QUIET_MODE.load(Ordering::SeqCst)
}

/// Enable verbose mode (emits detailed progress output)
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

/// Print to stderr only if not in quiet mode (for warnings)
#[macro_export]
macro_rules! warn_print {
    ($($arg:tt)*) => {
        if !$crate::output::is_quiet() {
            eprintln!($($arg)*);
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
