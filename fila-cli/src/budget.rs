// SPDX-License-Identifier: blessing
//! Bounded output for agent-facing JSON (Stage 3).
//!
//! Pure functions over the serialized document: `--json-metadata` keeps only
//! triage fields (path, line range, kind, score); `--max-bytes` then trims
//! `results[].content` first and drops trailing results second, until the
//! document plus its newline fits the bound.
//!
//! What was cut is recorded honestly in a `truncated: {content: bool, results:
//! usize}` key that appears only when something actually was cut, so an
//! unbounded or already-fitting document is byte-identical to the plain one.

use serde_json::Value;

/// What was removed from a document to meet the byte bound.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Truncation {
    /// `results[].content` was cut on at least one result.
    pub content: bool,
    /// Number of trailing results dropped.
    pub results: usize,
}

impl Truncation {
    /// Nothing was cut: the document goes out with no `truncated` key.
    pub fn is_none(&self) -> bool {
        !self.content && self.results == 0
    }
}

/// Serialized size of the document as emitted (plus the newline `write_json` appends).
fn emitted_len(doc: &Value) -> usize {
    doc.to_string().len() + 1
}

/// Halve every result's `content` until the document fits `max_bytes`.
///
/// Each round halves all non-empty contents, so it converges in at most
/// `content.len()` rounds (bounded, no recursion). A single trim could overshoot
/// on multi-byte characters; halving cannot.
pub fn truncate_content(doc: &mut Value, max_bytes: usize) -> Truncation {
    if emitted_len(doc) <= max_bytes {
        return Truncation::default();
    }
    let mut cut = false;
    for _ in 0..64 {
        let mut progressed = false;
        {
            let Some(results) = doc.get_mut("results").and_then(|r| r.as_array_mut()) else {
                return Truncation {
                    content: cut,
                    results: 0,
                };
            };
            for result in results.iter_mut() {
                let Some(content) = result.get("content").and_then(|c| c.as_str()) else {
                    continue;
                };
                if content.is_empty() {
                    continue;
                }
                let keep = content.len() / 2;
                result["content"] = Value::from(&content[..keep]);
                progressed = true;
                cut = true;
            }
        }
        if !progressed {
            break;
        }
        if emitted_len(doc) <= max_bytes {
            break;
        }
    }
    Truncation {
        content: cut,
        results: 0,
    }
}

/// Drop trailing results (weakest scores last) until the document fits `max_bytes`.
///
/// Run after [`truncate_content`]; returns how many results were dropped.
pub fn drop_results(doc: &mut Value, max_bytes: usize) -> usize {
    if emitted_len(doc) <= max_bytes {
        return 0;
    }
    let mut dropped = 0;
    loop {
        let exhausted = {
            let Some(results) = doc.get_mut("results").and_then(|r| r.as_array_mut()) else {
                return dropped;
            };
            if results.is_empty() {
                true
            } else {
                results.pop();
                false
            }
        };
        if exhausted {
            return dropped;
        }
        dropped += 1;
        if emitted_len(doc) <= max_bytes {
            return dropped;
        }
    }
}

/// Apply the byte bound and record what was cut, honestly: the `truncated` key
/// appears only when something actually was removed.
pub fn apply(doc: &mut Value, max_bytes: usize) -> Truncation {
    let mut record = truncate_content(doc, max_bytes);
    record.results = drop_results(doc, max_bytes);
    if !record.is_none() {
        doc.as_object_mut().expect("documents are objects").insert(
            "truncated".into(),
            serde_json::json!({ "content": record.content, "results": record.results }),
        );
    }
    record
}

/// Keep only what an agent needs to triage: path, line range, kind, score.
///
/// Content, signature, and context fields are removed; the result count is
/// untouched. Applied before the byte bound.
pub fn keep_metadata_only(doc: &mut Value) {
    let Some(results) = doc.get_mut("results").and_then(|r| r.as_array_mut()) else {
        return;
    };
    for result in results.iter_mut() {
        let Some(map) = result.as_object_mut() else {
            continue;
        };
        for key in [
            "content",
            "signature",
            "context_prev",
            "context_next",
            "context",
        ] {
            map.remove(key);
        }
    }
}
