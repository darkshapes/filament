// SPDX-License-Identifier: blessing
//! Shared fixtures for docs-gen tests: throwaway workspaces.
#![allow(dead_code)]

use std::fs;
use std::path::Path;

use docs_gen::render_all;
use tempfile::TempDir;

pub fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

/// Throwaway workspace with the standard project-name fact.
pub fn setup() -> TempDir {
    let tmp = tempfile::tempdir().unwrap();
    write(
        tmp.path(),
        docs_gen::GENERATED_FACTS,
        "[facts.project-name]\nbody = \"filament\"\n",
    );
    snippet(
        &tmp,
        "caution",
        "> [!CAUTION]\n> Regenerate with `just docs`.",
    );
    tmp
}

pub fn index(tmp: &TempDir, body: &str) {
    write(tmp.path(), docs_gen::INDEX, body);
}

pub fn snippet(tmp: &TempDir, sid: &str, body: &str) {
    write(
        tmp.path(),
        &format!("{}/{sid}.md", docs_gen::REF_DIR),
        &format!("# ref:{sid}\n\n{body}\n"),
    );
}

pub fn render_err(tmp: &TempDir) -> String {
    render_all(tmp.path()).unwrap_err().to_string()
}

pub fn rendered(tmp: &TempDir) -> std::collections::BTreeMap<String, String> {
    render_all(tmp.path()).unwrap()
}

pub fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
