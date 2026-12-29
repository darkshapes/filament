// SPDX-License-Identifier: blessing
//! Machine-derived facts: extractors run by `gen-docs --facts`, which writes
//! `docs-gen/gen/generated.toml`. `--check`/`docs` never invoke these; they read
//! committed fact files only.

pub mod cli_flags;
pub mod env_vars;
pub mod schema;

use std::collections::BTreeMap;
use std::path::Path;

/// Every generated fact body, keyed by fact name.
pub fn generate_all(root: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let mut facts = BTreeMap::new();
    facts.insert(
        "cli-flags".to_string(),
        cli_flags::render(&fila_cli::cli::command()),
    );
    facts.insert("env-vars".to_string(), env_vars::render(root)?);
    facts.insert("schema-versions".to_string(), schema::render(root)?);
    Ok(facts)
}
