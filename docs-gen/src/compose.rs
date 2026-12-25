//! Output composition: fragment loading, include rendering, generated sections.

use std::collections::BTreeMap;
use std::path::Path;

use crate::manifest::{load_manifest, Output};
use crate::markers::{compose_markers, section};
use crate::{load_facts, md_files, read_existing, HEADER, JOIN, REF_DIR};

/// Load `docs-gen/ref/*.md` fragments: ID -> body (header line stripped, trimmed).
pub fn load_fragments(root: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for path in md_files(root, REF_DIR) {
        let fid = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let body = std::fs::read_to_string(&path)
            .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        let lines: Vec<&str> = body.lines().collect();
        let head = lines.first().map(|l| l.trim()).unwrap_or("");
        if head != format!("# ref:{fid}") {
            anyhow::bail!(
                "{REF_DIR}/{}: first line must be exactly '# ref:{fid}'",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
        }
        let body = lines[1..].join("\n");
        out.insert(fid, body.trim_matches('\n').to_string());
    }
    Ok(out)
}

/// Render all manifest outputs to target path (relative) -> content.
pub fn render_all(root: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let outputs = load_manifest(root)?;
    let frags = load_fragments(root)?;
    let bodies = load_facts(root)?;
    let mut rendered = BTreeMap::new();
    for out in outputs.values() {
        let content = render(root, out, &frags, &bodies)?;
        rendered.insert(out.path.clone(), content);
    }
    Ok(rendered)
}

/// Render one output entry.
pub fn render(
    root: &Path,
    out: &Output,
    frags: &BTreeMap<String, String>,
    bodies: &BTreeMap<String, String>,
) -> anyhow::Result<String> {
    let rel = &out.path;
    if !out.include.is_empty() {
        let mut content = compose_includes(rel, &out.include, frags)?;
        for key in &out.generate {
            let section = section(key, bodies)?;
            content = format!("{}\n\n{section}\n", content.trim_end_matches('\n'));
        }
        return Ok(content);
    }
    let existing = read_existing(root, rel);
    if out.generate.is_empty() && out.fragment.is_empty() {
        return existing.ok_or_else(|| {
            anyhow::anyhow!("{rel}: output has neither 'include', 'generate', nor 'fragment'")
        });
    }
    compose_markers(rel, out, frags, bodies, existing.as_deref())
}

/// Full regeneration from fragments with provenance markers.
fn compose_includes(
    rel: &str,
    includes: &[String],
    frags: &BTreeMap<String, String>,
) -> anyhow::Result<String> {
    let mut parts = vec![HEADER.to_string()];
    for inc in includes {
        parts.push(format!("<!-- ref:{inc} -->"));
        let body = frags.get(inc).cloned().ok_or_else(|| {
            let avail: Vec<String> = frags.keys().map(|i| format!("ref:{i}")).collect();
            let avail = if avail.is_empty() {
                "none".to_string()
            } else {
                avail.join(", ")
            };
            anyhow::anyhow!("{rel}: unknown fragment '{inc}'; available: {avail}")
        })?;
        parts.push(body);
    }
    let joined = parts.join(JOIN);
    Ok(format!("{}\n", joined.trim_matches('\n')))
}
