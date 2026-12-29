// SPDX-License-Identifier: blessing
//! Marker-region composition: `<!-- BEGIN/END GENERATED -->` fact sections and
//! `<!-- BEGIN/END GENERATED -->` snippet regions spliced into hand-written files.

use std::collections::BTreeMap;

use crate::manifest::Output;
use crate::{JOIN, MARKER_NOTE, MARK_CLOSE};

/// Replace generated sections and snippet regions in place, or create the
/// file when missing (created files carry the generated sections only).
pub fn compose_markers(
    rel: &str,
    out: &Output,
    snippets: &BTreeMap<String, String>,
    bodies: &BTreeMap<String, String>,
    existing: Option<&str>,
) -> anyhow::Result<String> {
    let Some(existing) = existing else {
        if out.generate.is_empty() {
            anyhow::bail!(
                "{rel}: snippet regions require hand-written content; \
                 'snippet' cannot create a missing target"
            );
        }
        let mut parts = Vec::new();
        for key in &out.generate {
            parts.push(section(key, bodies)?);
        }
        return Ok(format!("{}\n", parts.join(JOIN).trim_matches('\n')));
    };
    let mut text = existing.to_string();
    for key in &out.generate {
        let body = section(key, bodies)?;
        text = replace_region(&text, rel, key, body)?;
    }
    for sid in &out.snippet {
        let region = snippet_region(sid, snippets, rel)?;
        text = replace_region(&text, rel, sid, region)?;
    }
    Ok(text)
}

/// One `<!-- BEGIN/END GENERATED -->` section from a fact (markers included).
pub fn section(key: &str, bodies: &BTreeMap<String, String>) -> anyhow::Result<String> {
    let body = bodies.get(key).cloned().ok_or_else(|| {
        let avail = if bodies.is_empty() {
            "none".to_string()
        } else {
            bodies.keys().cloned().collect::<Vec<_>>().join(", ")
        };
        anyhow::anyhow!("unknown generated section '{key}'; available: {avail}")
    })?;
    Ok(generated_region(key, &body))
}

/// One `<!-- BEGIN/END GENERATED -->` snippet region: provenance marker plus body.
fn snippet_region(
    sid: &str,
    snippets: &BTreeMap<String, String>,
    rel: &str,
) -> anyhow::Result<String> {
    let body = lookup_snippet(rel, sid, snippets)?;
    Ok(generated_region(sid, &body))
}

/// Resolve a snippet id, with an actionable error listing available ids.
fn lookup_snippet(
    rel: &str,
    sid: &str,
    snippets: &BTreeMap<String, String>,
) -> anyhow::Result<String> {
    if let Some(body) = snippets.get(sid) {
        return Ok(body.clone());
    }
    let avail = if snippets.is_empty() {
        "none".to_string()
    } else {
        snippets
            .keys()
            .map(|i| format!("ref:{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    anyhow::bail!("{rel}: unknown snippet '{sid}'; available: {avail}")
}

/// Canonical marker pair around `body`, with the caution note on both markers.
fn generated_region(name: &str, body: &str) -> String {
    format!(
        "<!-- BEGIN GENERATED: {name}{MARKER_NOTE}{MARK_CLOSE}\n{body}\n\
         <!-- END GENERATED: {name}{MARKER_NOTE}{MARK_CLOSE}"
    )
}

/// Splice `body` between `<!-- BEGIN GENERATED: <name> -->` and `<!-- END
/// GENERATED: <name> -->` markers, matched by name prefix so hand-edited
/// marker notes are normalized on regeneration. Errors when a marker is
/// absent.
fn replace_region(text: &str, rel: &str, name: &str, body: String) -> anyhow::Result<String> {
    let begin = format!("<!-- BEGIN GENERATED: {name}");
    let end = format!("<!-- END GENERATED: {name}");
    let Some((head, rest)) = text.split_once(&begin) else {
        anyhow::bail!("{rel}: missing '{begin}' marker");
    };
    let Some((_, after_name)) = rest.split_once(&end) else {
        anyhow::bail!("{rel}: missing '{end}' marker");
    };
    // The END marker closes at the first ` -->`, whatever the note suffix.
    let Some(offset) = after_name.find(MARK_CLOSE) else {
        anyhow::bail!("{rel}: unterminated END marker '{end}'");
    };
    let tail = &after_name[offset + MARK_CLOSE.len()..];
    Ok(format!("{head}{body}{tail}"))
}
