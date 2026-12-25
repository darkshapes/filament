//! Compose docs outputs from fragments and generated facts. See .plans/docs-dedup.md.

use std::path::{Path, PathBuf};

pub mod cli;
mod compose;
mod facts;
pub mod facts_gen;
mod manifest;
mod markers;

pub use compose::{render, render_all};
pub use facts::{load_facts, render_generated};
pub use manifest::load_manifest;

pub const INDEX: &str = "docs-gen/index.toml";
pub const FACTS: &str = "docs-gen/gen/facts.toml";
/// Machine-derived facts, rewritten by `gen-docs --facts`.
pub const GENERATED_FACTS: &str = "docs-gen/gen/generated.toml";
pub const REF_DIR: &str = "docs-gen/ref";
pub const HEADER: &str =
    "<!-- GENERATED via just docs (docs-gen); edit fragments in docs-gen/ref/, not this file -->";
pub const FRAGMENT_BEGIN: &str = "<!-- BEGIN FRAGMENT: ";
pub const FRAGMENT_END_MARK: &str = "<!-- END FRAGMENT: ";
pub const MARK_CLOSE: &str = " -->";
pub const JOIN: &str = "\n\n";

/// User-facing configuration error.
pub type Error = anyhow::Error;

/// Load one required TOML source relative to `root`.
pub fn load_toml(root: &Path, rel: &str) -> anyhow::Result<toml::Table> {
    let path = root.join(rel);
    if !path.is_file() {
        anyhow::bail!("missing manifest or facts source: {rel}");
    }
    let text =
        std::fs::read_to_string(&path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| anyhow::anyhow!("{rel}: {e}"))
}

/// Read a text file if it exists, else None.
pub fn read_existing(root: &Path, rel: &str) -> Option<String> {
    let path = root.join(rel);
    if path.is_file() {
        std::fs::read_to_string(&path).ok()
    } else {
        None
    }
}

/// Sorted paths of `root/dir/*.md`.
pub fn md_files(root: &Path, dir: &str) -> Vec<PathBuf> {
    let dir = root.join(dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
    out.sort();
    out
}
