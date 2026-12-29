// SPDX-License-Identifier: blessing
//! Output composition: snippet loading, include rendering, generated sections.

use std::collections::BTreeMap;
use std::path::Path;

use crate::manifest::{load_manifest, Output};
use crate::markers::{compose_markers, section};
use crate::{load_facts, md_files, read_existing, JOIN, REF_DIR};

/// Snippet id carrying the top-of-document caution blurb.
pub const CAUTION: &str = "caution";

/// Load `docs-gen/ref/*.md` snippets: ID -> body (header line stripped, trimmed).
pub fn load_snippets(root: &Path) -> anyhow::Result<BTreeMap<String, String>> {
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
    let snippets = load_snippets(root)?;
    let bodies = load_facts(root)?;
    let mut rendered = BTreeMap::new();
    for out in outputs.values() {
        let content = render(root, out, &snippets, &bodies)?;
        rendered.insert(out.path.clone(), content);
    }
    Ok(rendered)
}

/// Render one output entry, with the caution blurb at the top.
pub fn render(
    root: &Path,
    out: &Output,
    frags: &BTreeMap<String, String>,
    bodies: &BTreeMap<String, String>,
) -> anyhow::Result<String> {
    let content = render_content(root, out, frags, bodies)?;
    let blurb = frags.get(CAUTION).ok_or_else(|| {
        anyhow::anyhow!("missing '{CAUTION}' snippet in {REF_DIR}/; expected '# ref:{CAUTION}'")
    })?;
    Ok(insert_blurb(&content, blurb))
}

/// Render one output entry without the caution blurb.
fn render_content(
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
    if out.generate.is_empty() && out.snippet.is_empty() {
        return existing.ok_or_else(|| {
            anyhow::anyhow!("{rel}: output has neither 'include', 'generate', nor 'snippet'")
        });
    }
    compose_markers(rel, out, frags, bodies, existing.as_deref())
}

/// Ensure `blurb` appears exactly once right after frontmatter (or at line 1),
/// followed by a blank line. Idempotent: every leading copy (compared
/// whitespace-tolerantly) is stripped before the canonical copy is inserted.
fn insert_blurb(text: &str, blurb: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    // Insertion point: past the frontmatter block, else line 1.
    let mut at = 0;
    if lines.first().copied() == Some("---") {
        if let Some(end) = lines[1..].iter().position(|l| *l == "---") {
            at = end + 2;
        }
    }
    let at = at.min(lines.len());
    let head = &lines[..at];
    let mut tail = &lines[at..];
    // Strip every leading copy of the blurb, then drop blank separator lines.
    let bl: Vec<&str> = blurb.split('\n').skip_while(|l| l.is_empty()).collect();
    loop {
        if tail.len() < bl.len()
            || !tail[..bl.len()]
                .iter()
                .zip(&bl)
                .all(|(a, b)| a.trim() == b.trim())
        {
            break;
        }
        tail = &tail[bl.len()..];
        tail = skip_blanks(tail);
    }
    let mut out = head.to_vec();
    out.extend(bl);
    if !tail.is_empty() && !tail[0].is_empty() {
        out.push("");
    }
    out.extend_from_slice(tail);
    format!("{}\n", out.join("\n").trim_matches('\n'))
}

/// Skip leading blank lines.
fn skip_blanks<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    let mut i = 0;
    while i < lines.len() && lines[i].is_empty() {
        i += 1;
    }
    &lines[i..]
}

/// Full regeneration from snippets with provenance markers.
fn compose_includes(
    rel: &str,
    includes: &[String],
    frags: &BTreeMap<String, String>,
) -> anyhow::Result<String> {
    let mut parts = Vec::new();
    for inc in includes {
        parts.push(format!("<!-- ref:{inc} -->"));
        let body = frags.get(inc).cloned().ok_or_else(|| {
            let avail: Vec<String> = frags.keys().map(|i| format!("ref:{i}")).collect();
            let avail = if avail.is_empty() {
                "none".to_string()
            } else {
                avail.join(", ")
            };
            anyhow::anyhow!("{rel}: unknown snippet '{inc}'; available: {avail}")
        })?;
        parts.push(body);
    }
    let joined = parts.join(JOIN);
    Ok(format!("{}\n", joined.trim_matches('\n')))
}
