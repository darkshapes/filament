//! Marker-region composition: `<!-- BEGIN/END GENERATED -->` fact sections and
//! `<!-- BEGIN/END FRAGMENT -->` prose regions spliced into hand-written files.

use std::collections::BTreeMap;

use crate::manifest::Output;
use crate::{FRAGMENT_BEGIN, FRAGMENT_END_MARK, HEADER, JOIN, MARK_CLOSE};

/// Replace generated sections and fragment regions in place, or create the
/// file when missing (created files carry the generated sections only).
pub fn compose_markers(
    rel: &str,
    out: &Output,
    frags: &BTreeMap<String, String>,
    bodies: &BTreeMap<String, String>,
    existing: Option<&str>,
) -> anyhow::Result<String> {
    let Some(existing) = existing else {
        if out.generate.is_empty() {
            anyhow::bail!(
                "{rel}: fragment regions require hand-written content; \
                 'fragment' cannot create a missing target"
            );
        }
        let mut parts = vec![HEADER.to_string()];
        for key in &out.generate {
            parts.push(section(key, bodies)?);
        }
        return Ok(format!("{}\n", parts.join(JOIN).trim_matches('\n')));
    };
    let mut text = existing.to_string();
    for key in &out.generate {
        let body = section(key, bodies)?;
        text = replace_region(
            &text,
            rel,
            &format!("<!-- BEGIN GENERATED: {key}{MARK_CLOSE}"),
            &format!("<!-- END GENERATED: {key}{MARK_CLOSE}"),
            body,
        )?;
    }
    for fid in &out.fragment {
        let region = fragment_region(fid, frags, rel)?;
        text = replace_region(
            &text,
            rel,
            &format!("{FRAGMENT_BEGIN}{fid}{MARK_CLOSE}"),
            &format!("{FRAGMENT_END_MARK}{fid}{MARK_CLOSE}"),
            region,
        )?;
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
    Ok(format!(
        "<!-- BEGIN GENERATED: {key} -->\n{body}\n<!-- END GENERATED: {key} -->"
    ))
}

/// One `<!-- BEGIN/END FRAGMENT -->` region: provenance marker plus body.
fn fragment_region(
    fid: &str,
    frags: &BTreeMap<String, String>,
    rel: &str,
) -> anyhow::Result<String> {
    let body = lookup_fragment(rel, fid, frags)?;
    Ok(format!(
        "{FRAGMENT_BEGIN}{fid}{MARK_CLOSE}\n{HEADER}\n{body}\n{FRAGMENT_END_MARK}{fid}{MARK_CLOSE}"
    ))
}

/// Resolve a fragment id, with an actionable error listing available ids.
fn lookup_fragment(
    rel: &str,
    fid: &str,
    frags: &BTreeMap<String, String>,
) -> anyhow::Result<String> {
    if let Some(body) = frags.get(fid) {
        return Ok(body.clone());
    }
    let avail = if frags.is_empty() {
        "none".to_string()
    } else {
        frags
            .keys()
            .map(|i| format!("ref:{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    anyhow::bail!("{rel}: unknown fragment '{fid}'; available: {avail}")
}

/// Splice `body` between `begin`/`end` markers (markers included), erroring
/// when either marker is absent.
fn replace_region(
    text: &str,
    rel: &str,
    begin: &str,
    end: &str,
    body: String,
) -> anyhow::Result<String> {
    if !text.contains(begin) || !text.contains(end) {
        anyhow::bail!("{rel}: missing '{begin}' / '{end}' markers");
    }
    let (head, rest) = text.split_once(begin).unwrap();
    let (_, tail) = rest.split_once(end).unwrap();
    Ok(format!("{head}{body}{tail}"))
}
