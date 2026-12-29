// SPDX-License-Identifier: blessing
//! Manifest parsing: `[outputs.<name>]` entries from docs-gen/index.toml.

use std::collections::BTreeMap;
use std::path::Path;

use crate::{load_toml, Error, INDEX};

/// One `[outputs.<name>]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub path: String,
    pub include: Vec<String>,
    pub generate: Vec<String>,
    pub snippet: Vec<String>,
}

/// Load and validate all manifest outputs, keyed by name.
pub fn load_manifest(root: &Path) -> anyhow::Result<BTreeMap<String, Output>> {
    let data = load_toml(root, INDEX)?;
    let table = match data.get("outputs") {
        Some(toml::Value::Table(t)) => t.clone(),
        Some(_) => anyhow::bail!("{INDEX}: 'outputs' must be a table"),
        None => toml::map::Map::new(),
    };
    let mut out = BTreeMap::new();
    for (name, entry) in table {
        out.insert(name, read_output(&entry)?);
    }
    Ok(out)
}

/// Validate a single `[outputs.<name>]` entry.
fn read_output(entry: &toml::Value) -> Result<Output, Error> {
    let table = entry
        .as_table()
        .ok_or_else(|| anyhow::anyhow!("{INDEX}: [outputs.*] must be a table"))?;
    reject_renamed_keys(table)?;
    let path = table
        .get("path")
        .and_then(toml::Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("{INDEX}: [outputs.*] needs a 'path'"))?
        .to_string();
    let include = string_list(table, "include")?;
    let generate = string_list(table, "generate")?;
    let snippet = string_list(table, "snippet")?;
    Ok(Output {
        path,
        include,
        generate,
        snippet,
    })
}

/// Reject manifest keys renamed in an earlier revision.
fn reject_renamed_keys(table: &toml::map::Map<String, toml::Value>) -> Result<(), Error> {
    if table.contains_key("fragment") {
        anyhow::bail!("{INDEX}: manifest key 'fragment' was renamed to 'snippet'; rename it");
    }
    Ok(())
}

/// Read an optional list-of-strings field; defaults to empty.
fn string_list(
    table: &toml::map::Map<String, toml::Value>,
    field: &str,
) -> Result<Vec<String>, Error> {
    let Some(value) = table.get(field) else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("{INDEX}: [outputs.*].{field} must be a list of strings"))?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let s = item.as_str().ok_or_else(|| {
            anyhow::anyhow!("{INDEX}: [outputs.*].{field} must be a list of strings")
        })?;
        out.push(s.to_string());
    }
    Ok(out)
}
