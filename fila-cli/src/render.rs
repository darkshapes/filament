//! Presentation layer: the only place `fila` formats data for humans or agents.
//!
//! Data calls (`crate::demongrep`, `crate::brahm`) never print; every function here
//! takes products and writes to stdout. JSON output is a single compact document
//! matching demongrep's existing `JsonOutput` shape (a stable contract for agents).

use std::io::{self, Write};

use anyhow::Result;
use serde::Serialize;

use crate::demongrep::{IndexProducts, SearchProducts, StatsProducts};
use demongrep::SearchResult;

/// JSON shape of a search result; mirrors demongrep's existing `JsonResult` schema.
#[derive(Serialize)]
struct SearchResultJson {
    path: String,
    start_line: usize,
    end_line: usize,
    kind: String,
    content: String,
    score: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_prev: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_next: Option<String>,
}

impl From<&SearchResult> for SearchResultJson {
    fn from(r: &SearchResult) -> Self {
        Self {
            path: r.path.clone(),
            start_line: r.start_line,
            end_line: r.end_line,
            kind: r.kind.clone(),
            content: r.content.clone(),
            score: r.score,
            signature: r.signature.clone(),
            context_prev: r.context_prev.clone(),
            context_next: r.context_next.clone(),
        }
    }
}

/// Render a search result set as one compact JSON document on stdout.
pub fn search_json(products: &SearchProducts) -> Result<()> {
    let json = serde_json::json!({
        "query": products.query,
        "results": products.results.iter().map(|r| SearchResultJson::from(r)).collect::<Vec<_>>(),
        "timing": products.timings,
    });
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{json}")?;
    Ok(())
}

/// Render search results for a human reader.
pub fn search_text(products: &SearchProducts, content: bool, compact: bool, show_scores: bool) -> Result<()> {
    let mut out = String::new();

    if compact {
        let mut seen = std::collections::HashSet::new();
        for r in &products.results {
            if seen.insert(r.path.as_str()) {
                out.push_str(&r.path);
                out.push('\n');
            }
        }
        io::stdout().write_all(out.as_bytes())?;
        return Ok(());
    }

    out.push_str("Search Results\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    out.push_str(&format!("Query: \"{}\"\n", products.query));
    out.push_str(&format!("Found {} results\n\n", products.results.len()));

    if let Some(t) = &products.timings {
        out.push_str("Timing:\n");
        out.push_str(&format!("   Total: {} ms | Embed: {} ms | Search: {} ms\n", t.total_ms, t.embed_ms, t.search_ms));
        if let Some(rerank) = t.rerank_ms {
            out.push_str(&format!("   Reranking: {rerank} ms\n"));
        }
        out.push('\n');
    }

    if products.results.is_empty() {
        out.push_str("No matches found.\n");
        io::stdout().write_all(out.as_bytes())?;
        return Ok(());
    }

    for r in &products.results {
        out.push_str(&"─".repeat(60));
        out.push('\n');
        out.push_str(&format!("{}\n", r.path));
        out.push_str(&format!("   Lines {}-{} • {}\n", r.start_line, r.end_line, r.kind));
        if let Some(sig) = &r.signature {
            out.push_str(&format!("   {sig}\n"));
        }
        if show_scores {
            out.push_str(&format!("   Score: {:.3}\n", r.score));
        }
        if content {
            out.push_str("   Content:\n");
            for line in r.content.lines().take(10) {
                out.push_str(&format!("   │ {line}\n"));
            }
            if r.content.lines().count() > 10 {
                out.push_str("   │ ...\n");
            }
        } else {
            let snippet: String = r.content.lines().take(3).collect::<Vec<_>>().join(" ");
            let snippet = if snippet.len() > 100 { format!("{}...", &snippet[..100]) } else { snippet };
            out.push_str(&format!("   {snippet}\n"));
        }
        out.push('\n');
    }

    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Render index products as a single JSON document.
pub fn index_json(products: &IndexProducts) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{}", serde_json::to_string(products)?)?;
    Ok(())
}

/// Render index products for a human reader.
pub fn index_text(products: &IndexProducts) -> Result<()> {
    let mut out = String::new();
    out.push_str("Index\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    out.push_str(&format!("Database: {}\n", products.database_path.display()));
    out.push_str(&format!("Model:    {} ({} dims)\n", products.model, products.dimensions));
    if products.dry_run {
        out.push_str("Mode:     dry run (nothing written)\n");
        out.push_str(&format!("Files that would be indexed: {}\n", products.files_discovered));
    } else {
        out.push_str(&format!("Files discovered: {}\n", products.files_discovered));
        out.push_str(&format!("Files indexed:    {}\n", products.files_indexed));
        out.push_str(&format!("Files unchanged:  {}\n", products.files_unchanged));
        out.push_str(&format!("Files deleted:    {}\n", products.files_deleted));
        out.push_str(&format!("Chunks created:   {}\n", products.chunks_created));
        out.push_str(&format!("Chunks in store:  {}\n", products.chunks_in_store));
        out.push_str(&format!("FTS documents:    {}\n", products.fts_documents));
        out.push_str(&format!("Store size:       {:.2} MB\n", products.store_bytes as f64 / (1024.0 * 1024.0)));
    }
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Render stats products as a single JSON document.
pub fn stats_json(products: &StatsProducts) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{}", serde_json::to_string(products)?)?;
    Ok(())
}

/// Render stats products for a human reader.
pub fn stats_text(products: &StatsProducts) -> Result<()> {
    let mut out = String::new();
    out.push_str("Stats\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    out.push_str(&format!("Database:   {}\n", products.database_path.display()));
    out.push_str(&format!("Chunks:     {}\n", products.chunks));
    out.push_str(&format!("Files:      {}\n", products.files));
    out.push_str(&format!("Indexed:    {}\n", if products.indexed { "yes" } else { "no" }));
    out.push_str(&format!("Dimensions: {}\n", products.dimensions));
    out.push_str(&format!("Size:       {:.2} MB\n", products.bytes as f64 / (1024.0 * 1024.0)));
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Render any summary product (e.g. the brahm analysis summary) as one JSON document.
pub fn summary_json<T: Serialize>(value: &T) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{}", serde_json::to_string(value)?)?;
    Ok(())
}