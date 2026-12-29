// SPDX-License-Identifier: blessing
//! Stage 2 pipe seam: narrow a search to graph-relevant files
//! (`search --narrow`).
//!
//! Two accepted documents: a `fila report -o DIR -f json` architecture artifact
//! (`ARCHITECTURE.json`, whose `schema_version` is pinned by
//! `grahm::architecture::ARCHITECTURE_SCHEMA_VERSION` and checked by
//! `grahm/tests/schema_version.rs`), or a bare path list
//! (`{"paths": [...]}` / `["a.rs", ...]`) for allowlists built with `jq`.
//!
//! Path semantics: an allowlist entry is a file path or a directory prefix,
//! always relative to the repository root. A hit matches when its path is the
//! entry, or sits under the entry as a directory.

use std::io::{self, Read};
use std::path::Path;

use anyhow::{anyhow, Result};
use serde_json::Value;

/// A narrowed search: the files a candidate document deems relevant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateSet {
    /// File paths and directory prefixes, repository-relative, `/`-separated.
    pub entries: Vec<String>,
}

fn read_stdin() -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    io::stdin().read_to_end(&mut raw)?;
    if raw.iter().all(u8::is_ascii_whitespace) {
        return Err(anyhow!(
            "search --narrow - requires a candidate document on stdin; got empty input"
        ));
    }
    Ok(raw)
}

/// Parse a candidate document and build the allowlist.
pub fn parse(raw: &[u8]) -> Result<Vec<String>> {
    let doc: Value = serde_json::from_slice(raw)
        .map_err(|e| anyhow!("candidate document is not valid JSON: {e}"))?;
    // A bare list is `{"paths": [...]}` or a top-level array; anything else is an
    // architecture document.
    if doc.get("paths").is_some() {
        return from_path_list(array(&doc, "paths")?);
    }
    if let Value::Array(items) = &doc {
        return from_path_list(items);
    }
    from_architecture(&doc)
}

/// A bare path list: `{"paths": [...]}` or `["a.rs", ...]`.
fn from_path_list(items: &[Value]) -> Result<Vec<String>> {
    let mut entries = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let Some(text) = item.as_str() else {
            return Err(anyhow!("paths[{i}] is not a string"));
        };
        push_entry(&mut entries, text);
    }
    finish(entries)
}

/// Extract the allowlist from an architecture document's four path-bearing sections.
fn from_architecture(doc: &Value) -> Result<Vec<String>> {
    let version = doc
        .get("schema_version")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("architecture document is missing `schema_version`"))?;
    if version != grahm::architecture::ARCHITECTURE_SCHEMA_VERSION {
        return Err(anyhow!(
            "schema_version mismatch: candidate document is v{version}, this `fila search \
             --narrow` consumes v{} — re-run `fila report` with this same `fila` build",
            grahm::architecture::ARCHITECTURE_SCHEMA_VERSION
        ));
    }
    let mut entries = Vec::new();
    // `file_path` is optional on a hotspot (an unnamed symbol still counts);
    // anything else that is not a string is a shape change, so it fails loudly.
    for section in ["hotspots", "entry_points", "api_routes"] {
        for item in array(doc, section)? {
            let value = &item["file_path"];
            if value.is_null() {
                continue;
            }
            let Some(text) = value.as_str() else {
                return Err(anyhow!("{section}[].file_path must be a string"));
            };
            push_entry(&mut entries, text);
        }
    }
    for layer in array(doc, "layers")? {
        for dir in array(layer, "directory_paths")? {
            let Some(dir) = dir.as_str() else {
                return Err(anyhow!("layers[].directory_paths must contain strings"));
            };
            push_entry(&mut entries, dir);
        }
    }
    finish(entries)
}

/// One section of an architecture document; a missing or null section is empty.
fn array<'a>(doc: &'a Value, key: &str) -> Result<&'a [Value]> {
    match doc.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(anyhow!("{key} must be an array")),
    }
}

/// Append one entry, skipping duplicates and empty values.
fn push_entry(entries: &mut Vec<String>, raw: &str) {
    let normalized = clean(raw, None);
    if normalized.is_empty() || entries.contains(&normalized) {
        return;
    }
    entries.push(normalized);
}

fn finish(entries: Vec<String>) -> Result<Vec<String>> {
    if entries.is_empty() {
        return Err(anyhow!(
            "candidate document contains no usable paths; expected `hotspots`, \
             `entry_points`, `layers[].directory_paths`, or `api_routes` to name files"
        ));
    }
    Ok(entries)
}

/// A path as written: `/`-separated, no leading `./`, no trailing `/`, and — when it
/// lives under `root` — relative to it. Index-tracked paths are absolute while
/// documents name files relative to the repository, so both sides need this.
fn clean(raw: &str, root: Option<&Path>) -> String {
    let text = raw.replace('\\', "/");
    let rooted = match root.and_then(|r| r.to_str()) {
        Some(root) => text
            .strip_prefix(root.trim_end_matches('/'))
            .map(|rest| rest.trim_start_matches('/').to_string())
            .unwrap_or(text),
        None => text,
    };
    rooted
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_string()
}

impl CandidateSet {
    /// An allowlist from raw document bytes.
    pub fn parse(raw: &[u8]) -> Result<CandidateSet> {
        Ok(CandidateSet {
            entries: parse(raw)?,
        })
    }

    /// An allowlist from a file, or from stdin when `path` is `-`.
    pub fn load(target: &str) -> Result<CandidateSet> {
        let raw = if target == "-" {
            read_stdin()?
        } else {
            std::fs::read(target)
                .map_err(|e| anyhow!("cannot read candidate document '{target}': {e}"))?
        };
        let label = if target == "-" { "<stdin>" } else { target };
        Self::parse(&raw).map_err(|e| anyhow!("{label}: {e}"))
    }

    /// True when `path` is the entry itself or sits under it as a directory.
    pub fn contains(&self, path: &str) -> bool {
        let path = clean(path, None);
        self.entries
            .iter()
            .any(|e| path == *e || path.starts_with(&format!("{e}/")))
    }

    /// True when any entry names a file `indexed_paths` contains.
    ///
    /// Index-tracked paths are absolute while documents name files relative to the
    /// repository, so both sides are made relative to `root` before comparing. Used
    /// as a preflight so a disjoint allowlist is known before the query is embedded.
    pub fn overlaps_rooted(&self, indexed_paths: &[String], root: &Path) -> bool {
        indexed_paths.iter().any(|p| {
            let relative = clean(p, Some(root));
            self.entries
                .iter()
                .any(|e| relative == *e || relative.starts_with(&format!("{e}/")))
        })
    }
}
