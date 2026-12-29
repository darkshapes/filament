// SPDX-License-Identifier: blessing
//! Stage 1 pipe seam: accept a `fila search -f json` document on stdin and
//! trace from its results (`trace --attached`).
//!
//! The document schema is pinned by `tests/contract.rs`; `SCHEMA_VERSION` must
//! match `render::SCHEMA_VERSION` or this module rejects every real pipe.
//! Line numbers arrive in dgrep's raw form and are converted only at the
//! `unify::trace_from_results` boundary (`Location::from_search_result`).

use std::io::{self, Read};

use anyhow::{anyhow, Result};
use serde::Deserialize;

use crate::dgrep::SearchResult;

/// The search document's schema version this consumer accepts.
/// Defined in `fila_hash::schema` (single source of truth).
const PRODUCER_SCHEMA_VERSION: u32 = fila_hash::schema::DOCUMENT_SCHEMA_VERSION;

/// A `fila search -f json` document as consumed by `trace --attached`.
#[derive(Debug, Deserialize)]
pub struct AttachedSearch {
    pub query: String,
    pub results: Vec<AttachedResult>,
}

/// One `results[]` entry; only the fields trace consumes are parsed.
#[derive(Debug, Deserialize)]
pub struct AttachedResult {
    pub path: String,
    /// 0-based, end-exclusive (dgrep convention).
    pub start_line: usize,
    pub end_line: usize,
    pub kind: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub score: f32,
}

/// Read stdin and parse one search document; empty stdin is an error.
pub fn from_stdin() -> Result<AttachedSearch> {
    let mut raw = Vec::new();
    io::stdin().read_to_end(&mut raw)?;
    if raw.iter().all(u8::is_ascii_whitespace) {
        return Err(anyhow!(
            "trace --attached requires a `fila search -f json` document on stdin; got empty input"
        ));
    }
    parse(&raw)
}

/// Parse a serialized search document, enforcing the schema contract.
pub fn parse(raw: &[u8]) -> Result<AttachedSearch> {
    let doc: serde_json::Value =
        serde_json::from_slice(raw).map_err(|e| anyhow!("stdin is not valid JSON: {e}"))?;
    let version = doc
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| anyhow!("attached document is missing `schema_version`"))?;
    if version != u64::from(PRODUCER_SCHEMA_VERSION) {
        return Err(anyhow!(
            "schema_version mismatch: producer emitted v{version}, this `fila trace \
             --attached` consumes v{PRODUCER_SCHEMA_VERSION} — re-run `fila search` with \
             this same `fila` build"
        ));
    }
    let attached: AttachedSearch = serde_json::from_value(doc)
        .map_err(|e| anyhow!("attached document is not a search document: {e}"))?;
    if attached.results.is_empty() {
        return Err(anyhow!(
            "attached search document has no results; nothing to trace"
        ));
    }
    Ok(attached)
}

impl AttachedSearch {
    /// The internal search-result shape (`unify::trace_from_results`).
    pub fn to_results(&self) -> Vec<SearchResult> {
        self.results
            .iter()
            .enumerate()
            .map(|(i, r)| SearchResult {
                id: i as u32,
                content: r.content.clone(),
                path: r.path.clone(),
                start_line: r.start_line,
                end_line: r.end_line,
                kind: r.kind.clone(),
                signature: None,
                docstring: None,
                context: None,
                hash: String::new(),
                distance: 0.0,
                score: r.score,
                context_prev: None,
                context_next: None,
            })
            .collect()
    }
}
