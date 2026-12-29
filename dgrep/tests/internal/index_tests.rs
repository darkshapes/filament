// SPDX-License-Identifier: blessing

//! Internal tests for the `index` module (mismatch error guidance).
//!
//! Included from `index/mod.rs` via `#[path]`.

use std::path::Path;

use crate::index::{model_mismatch_error, schema_mismatch_error};
use crate::vectordb::SCHEMA_VERSION;

#[test]
fn model_mismatch_error_is_actionable() {
    let meta = crate::vectordb::DbMetadata::current("old-model", 384);
    let err = model_mismatch_error(Path::new("/repo/.fila.db"), &meta, "new-model", 768);
    let msg = format!("{err:#}");
    assert!(
        msg.contains("/repo/.fila.db"),
        "must name the db path: {msg}"
    );
    assert!(
        msg.contains("old-model"),
        "must name the stored model: {msg}"
    );
    assert!(msg.contains("384"), "must name the stored dims: {msg}");
    assert!(
        msg.contains("new-model"),
        "must name the wanted model: {msg}"
    );
    assert!(msg.contains("768"), "must name the wanted dims: {msg}");
    assert!(
        msg.contains("Delete the database directory"),
        "must give the remediation: {msg}"
    );
    assert!(
        msg.contains("fila index"),
        "must give the re-index command: {msg}"
    );
}

#[test]
fn schema_mismatch_error_is_actionable() {
    let err = schema_mismatch_error(Path::new("/repo/.fila.db"), 1);
    let msg = format!("{err:#}");
    assert!(
        msg.contains("/repo/.fila.db"),
        "must name the db path: {msg}"
    );
    assert!(
        msg.contains("v1"),
        "must name the stored schema version: {msg}"
    );
    assert!(
        msg.contains(&format!("v{SCHEMA_VERSION}")),
        "must name the current schema version: {msg}"
    );
    assert!(
        msg.contains("Delete the database directory"),
        "must give the remediation: {msg}"
    );
    assert!(
        msg.contains("fila index"),
        "must give the re-index command: {msg}"
    );
}
