// SPDX-License-Identifier: blessing
//! CLI-facing helpers: arg parsing, writing outputs, drift checking.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::read_existing;

/// Parsed CLI arguments: check mode, facts mode, and workspace root.
#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub check: bool,
    pub facts: bool,
    pub root: PathBuf,
}

/// Bad-args sentinel; the bin prints usage and exits 2.
#[derive(Debug)]
pub struct BadArgs;

/// Parse `--check`, `--facts`, and `--root <path>`; root defaults to the
/// current directory. `--check` and `--facts` are mutually exclusive.
pub fn parse_args(argv: &[String]) -> Result<Args, BadArgs> {
    let mut check = false;
    let mut facts = false;
    let mut root = None;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--check" => check = true,
            "--facts" => facts = true,
            "--root" => {
                i += 1;
                root = argv.get(i).map(PathBuf::from);
                if root.is_none() {
                    return Err(BadArgs);
                }
            }
            _ => return Err(BadArgs),
        }
        i += 1;
    }
    if check && facts {
        return Err(BadArgs);
    }
    let root =
        root.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    Ok(Args { check, facts, root })
}

/// Write outputs, skipping unchanged files. Returns the number written.
pub fn write_all(root: &Path, rendered: &BTreeMap<String, String>) -> anyhow::Result<usize> {
    let mut written = 0;
    for (rel, text) in rendered {
        let path = root.join(rel);
        if read_existing(root, rel).as_deref() == Some(text.as_str()) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, text)?;
        written += 1;
    }
    Ok(written)
}

/// Drift lines (`<rel>` or `<rel> (missing)`) for outputs differing on disk.
pub fn drift(root: &Path, rendered: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for (rel, text) in rendered {
        let on_disk = read_existing(root, rel);
        if on_disk.as_deref() != Some(text.as_str()) {
            let suffix = if on_disk.is_none() { " (missing)" } else { "" };
            out.push(format!("{rel}{suffix}"));
        }
    }
    out
}
