//! One-shot model-load announcement.
//!
//! A process loads at most one ONNX session, and the load banner must not repeat
//! when several seams share that one session. The flag is process-global and set
//! on the first announcement. Tests reset it through the crate-internal test seam
//! in `embed/mod.rs`, so no production path can re-arm it.

use std::sync::atomic::{AtomicBool, Ordering};

static ANNOUNCED: AtomicBool = AtomicBool::new(false);

/// Whether this is the first announcement in the process.
pub fn first_load() -> bool {
    !ANNOUNCED.swap(true, Ordering::SeqCst)
}

/// Clear the flag so the next load announces again. Test seam: `pub` so an
/// integration test can re-arm it, and never reachable from a production path.
pub fn reset() {
    ANNOUNCED.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;

    #[test]
    #[serial]
    fn only_the_first_load_announces() {
        reset();
        assert!(first_load());
        assert!(!first_load());
        assert!(!first_load());
    }

    #[test]
    #[serial]
    fn reset_reannounces() {
        reset();
        assert!(first_load());
        reset();
        assert!(first_load());
        reset();
    }
}
