// SPDX-License-Identifier: blessing

//! Internal tests for the `database` module.
//!
//! Included from `database/mod.rs` via `#[path]`.

use crate::database::{CombinedStats, DatabaseType};

#[test]
fn test_database_type() {
    assert_eq!(DatabaseType::Local.name(), "Local");
    assert_eq!(DatabaseType::Global.name(), "Global");
}

#[test]
fn test_combined_stats_default() {
    let stats = CombinedStats::default();
    assert_eq!(stats.total_chunks, 0);
    assert_eq!(stats.total_files, 0);
}
