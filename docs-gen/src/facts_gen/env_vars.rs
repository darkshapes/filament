// SPDX-License-Identifier: blessing
//! `env-vars` fact: scan workspace source for environment-variable reads and
//! render a Markdown table (variable, crate, purpose). Hand-rolled scanner, no
//! regex crate: read calls are matched by literal prefixes and the nearest
//! preceding `///` doc-comment line supplies the purpose.

use std::path::Path;

/// Crates scanned, in table order; the crate label is the directory name.
const SCAN_DIRS: &[&str] = &["fila-cli/src", "dgrep/src"];

/// Read patterns matched literally: `env::var("`, `env::var_os("`. Only reads
/// matter; `set_var` sites (e.g. the HF_HUB_OFFLINE belt) are not reads.
const READS: &[&str] = &["env::var(\"", "env::var_os(\""];

/// Name of the const array that fila-cli loops over to snapshot tracked env
/// vars (`config.rs`); its string-literal entries are read sites too, since
/// the loop body calls `env::var(name)` with a non-literal name.
const ENV_ARRAY: &str = "ENV_VARS";

/// One read site: variable name, crate, purpose comment.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EnvVar {
    pub name: String,
    pub crate_name: String,
    pub purpose: String,
}

/// All env-var reads across [`SCAN_DIRS`], deduped and sorted by (name, crate).
pub fn scan(root: &Path) -> anyhow::Result<Vec<EnvVar>> {
    let mut found: Vec<EnvVar> = Vec::new();
    for dir in SCAN_DIRS {
        let abs = root.join(dir);
        if !abs.is_dir() {
            anyhow::bail!("missing scan dir: {dir}");
        }
        let crate_name = dir.split('/').next().unwrap_or(dir).to_string();
        for path in rs_files(&abs) {
            let text = std::fs::read_to_string(&path)
                .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            scan_text(&text, &crate_name, &mut found);
        }
    }
    found.sort();
    found.dedup();
    // One row per (variable, crate): a var read literally in one file and via
    // the ENV_VARS array in another still documents one fact per crate.
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    found.retain(|v| seen.insert((v.name.clone(), v.crate_name.clone())));
    Ok(found)
}

/// Sorted `.rs` files under `dir` (recursive, deterministic order).
fn rs_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut batch = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                batch.push(path);
            }
        }
        batch.sort();
        out.extend(batch);
    }
    out.sort();
    out
}

/// Find every read site in `text`, attaching the nearest preceding doc line.
/// `#[cfg(test)]` items and `mod tests { ... }` blocks are skipped so
/// test-only env juggling never reaches the table.
pub fn scan_text(text: &str, crate_name: &str, out: &mut Vec<EnvVar>) {
    let mut doc: Option<String> = None;
    let mut skip_block = false;
    let mut block_depth = 0i32;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if skip_block {
            block_depth += line.matches('{').count() as i32;
            block_depth -= line.matches('}').count() as i32;
            if block_depth <= 0 {
                skip_block = false;
            }
            i += 1;
            continue;
        }
        if trimmed.starts_with("#[cfg(test)]") {
            // The item below is test-only; if it opens a block, skip to its end.
            let next = lines.get(i + 1).copied().unwrap_or("");
            if next.contains('{') {
                skip_block = true;
                block_depth = next.matches('{').count() as i32 - next.matches('}').count() as i32;
                if block_depth <= 0 {
                    skip_block = false;
                }
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(rest) = doc_comment_body(trimmed) {
            doc = Some(rest.to_string());
            i += 1;
            continue;
        }
        let read = read_at(trimmed);
        // A pending purpose survives intervening non-comment lines (fn
        // signatures, let bindings) until a read consumes it; a later doc
        // comment replaces it.
        if let Some(name) = read {
            out.push(EnvVar {
                name: name.to_string(),
                crate_name: crate_name.to_string(),
                purpose: doc.clone().unwrap_or_default(),
            });
        }
        i += 1;
    }
    // Array-driven reads: a `const NAME: &[&str] = &[...];` block whose name is
    // referenced by an `env::var(` loop contributes one entry per literal.
    let mut seen: std::collections::HashSet<String> = out
        .iter()
        .map(|v| format!("{}\u{0}{}", v.name, v.crate_name))
        .collect();
    for (name, purpose) in array_reads(text) {
        if seen.insert(format!("{name}\u{0}{crate_name}")) {
            out.push(EnvVar {
                name,
                crate_name: crate_name.to_string(),
                purpose,
            });
        }
    }
}

/// Literal entries of the `ENV_VARS`-style const array, if the file also reads
/// env vars through a loop (non-literal `env::var(name)` call). The array's own
/// doc comment supplies the purpose.
fn array_reads(text: &str) -> Vec<(String, String)> {
    if !text.contains("env::var(name)") && !text.contains("env::var_os(name)") {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut doc = String::new();
    let mut in_array = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = doc_comment_body(trimmed) {
            doc = rest.to_string();
            continue;
        }
        if !in_array {
            if trimmed.starts_with(&format!("const {ENV_ARRAY}")) && trimmed.contains("&[") {
                in_array = true;
            }
            continue;
        }
        if trimmed.starts_with(']') {
            break;
        }
        if let Some(name) = quoted(trimmed) {
            out.push((name.to_string(), doc.clone()));
        }
    }
    out
}

/// First `"..."` literal on the line, if any.
fn quoted(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once('"')?;
    let (name, _) = rest.split_once('"')?;
    Some(name)
}

/// If `line` reads an env var by literal name, return the name. Names must be
/// SCREAMING_SNAKE so `env::var(key)` never matches.
fn read_at(line: &str) -> Option<&str> {
    let prefix = READS.iter().find(|p| line.contains(**p))?;
    let rest = line.split_once(*prefix)?.1;
    let name = rest.split_once('"')?.0;
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    ok.then_some(name)
}

/// Body of a `///` or `//!` doc line; None for other comment lines.
fn doc_comment_body(trimmed: &str) -> Option<&str> {
    let body = if let Some(rest) = trimmed.strip_prefix("//!") {
        rest
    } else {
        trimmed.strip_prefix("///")?
    };
    Some(body.trim())
}

/// Markdown table of scanned env vars.
pub fn render_table(vars: &[EnvVar]) -> String {
    let mut out = String::from("| Variable | Crate | Purpose |\n| -------- | ----- | ------- |\n");
    for var in vars {
        out.push_str(&format!(
            "| `{}` | {} | {} |\n",
            var.name,
            var.crate_name,
            md_escape(&var.purpose)
        ));
    }
    out.trim_end().to_string()
}

/// Escape pipes so table cells stay valid Markdown.
fn md_escape(text: &str) -> String {
    text.replace('|', "\\|")
}

/// Convenience: scan `root` and render the `env-vars` fact body.
pub fn render(root: &Path) -> anyhow::Result<String> {
    Ok(render_table(&scan(root)?))
}

#[cfg(test)]
mod tests {
    use super::{render_table, scan_text, EnvVar};

    #[test]
    fn finds_var_and_var_os_reads_only() {
        let text = "let a = std::env::var(\"A_VAR\").ok();\n\
                    let b = std::env::var_os(\"B_VAR\");\n\
                    unsafe { std::env::set_var(\"C_VAR\", \"1\") };\n";
        let mut out = Vec::new();
        scan_text(text, "x", &mut out);
        let names: Vec<&str> = out.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["A_VAR", "B_VAR"]);
    }

    #[test]
    fn skips_cfg_test_blocks() {
        let text = "let a = std::env::var(\"REAL_VAR\");\n\
                    #[cfg(test)]\n\
                    mod tests {\n\
                        #[test]\n\
                        fn t() {\n\
                            std::env::set_var(\"TEST_ONLY\", \"1\");\n\
                            let _ = std::env::var(\"TEST_ONLY\");\n\
                        }\n\
                    }\n";
        let mut out = Vec::new();
        scan_text(text, "x", &mut out);
        let names: Vec<&str> = out.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["REAL_VAR"]);
    }

    #[test]
    fn ignores_dynamic_names_and_macros() {
        let text = "let a = std::env::var(key);\nlet b = env!(\"CARGO_PKG_VERSION\");\n";
        let mut out = Vec::new();
        scan_text(text, "x", &mut out);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn attaches_nearest_doc_comment() {
        let text =
            "    /// State root override.\n    let v = std::env::var_os(\"FILAMENT_HOME\");\n\
                    let w = std::env::var(\"OTHER\");\n";
        let mut out = Vec::new();
        scan_text(text, "x", &mut out);
        assert_eq!(out[0].purpose, "State root override.");
        // The purpose persists until a later doc comment replaces it.
        assert_eq!(out[1].purpose, "State root override.");
    }

    #[test]
    fn table_escapes_pipes() {
        let vars = vec![EnvVar {
            name: "A".into(),
            crate_name: "c".into(),
            purpose: "does | things".into(),
        }];
        assert!(render_table(&vars).contains("| `A` | c | does \\| things |"));
    }
}
