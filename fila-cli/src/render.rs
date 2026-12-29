// SPDX-License-Identifier: blessing
//! Presentation layer: the only place `fila` formats data for humans or agents.
//!
//! Data calls (`crate::dgrep`, `crate::grahm`) never print; every function here
//! takes products and writes to stdout. JSON output is a single compact document
//! matching dgrep's existing `JsonOutput` shape (a stable contract for agents),
//! versioned via `schema_version` as its first field.
//!
//! Each `*_json` function splits into a pure `serde_json::Value` core (`*_json_value`)
//! and a thin stdout writer; the contract tests pin the cores without any subprocess.
//! Any key-set change requires a `SCHEMA_VERSION` bump.

use std::collections::HashSet;
use std::io::{self, Write};

use anyhow::Result;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::config::EnvSources;
use crate::dgrep::{IndexProducts, SearchProducts, StatsProducts};
use crate::model::{ModelEntry, ModelKind};
use crate::unify::{ExpandedHit, ImpactedNode, TraceProducts};
use dgrep::SearchResult;
use grahm::graph::{default_traversal_kinds, EdgeKind};

use crate::config::FilaConfig;

/// Schema version of every `fila --format json` document.
/// Bump on any key-set change; `fila-cli/tests/contract.rs` is the enforcement.
/// Defined in `fila_hash::schema` (single source of truth).
pub use fila_hash::schema::DOCUMENT_SCHEMA_VERSION as SCHEMA_VERSION;

/// Start a document with `schema_version` as its first key.
fn versioned(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let mut map = Map::new();
    map.insert("schema_version".into(), Value::from(SCHEMA_VERSION));
    for (k, v) in entries {
        map.insert(k.into(), v);
    }
    Value::Object(map)
}

/// A plain object without the document `schema_version` stamp (nested sections).
fn plain(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let mut map = Map::new();
    for (k, v) in entries {
        map.insert(k.into(), v);
    }
    Value::Object(map)
}

/// JSON shape of a search result; mirrors dgrep's existing `JsonResult` schema.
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

/// Build the search JSON document (pure; no stdout).
pub fn search_json_value(products: &SearchProducts) -> Value {
    let mut doc = versioned([
        ("query", Value::from(products.query.clone())),
        (
            "results",
            Value::Array(
                products
                    .results
                    .iter()
                    .map(|r| {
                        serde_json::to_value(SearchResultJson::from(r))
                            .expect("SearchResultJson is plain data")
                    })
                    .collect(),
            ),
        ),
        (
            "timing",
            serde_json::to_value(products.timings.as_ref()).unwrap_or(Value::Null),
        ),
    ]);
    // Only when a candidate allowlist was requested: `false` means it shared no files
    // with the index and the search ran unfiltered instead.
    if let Some(applied) = products.candidates_applied {
        doc.as_object_mut()
            .expect("versioned returns an object")
            .insert("candidates_applied".into(), Value::from(applied));
    }
    doc
}

/// Render a search result set as one compact JSON document on stdout.
pub fn search_json(products: &SearchProducts) -> Result<()> {
    write_json(&search_json_value(products))
}

/// Build the human-readable search text (pure; no stdout).
pub fn search_text_value(
    products: &SearchProducts,
    content: bool,
    compact: bool,
    show_scores: bool,
) -> String {
    let mut out = String::new();

    if compact {
        let mut seen = std::collections::HashSet::new();
        for r in &products.results {
            if seen.insert(r.path.as_str()) {
                out.push_str(&r.path);
                out.push('\n');
            }
        }
        return out;
    }

    out.push_str(&format!(
        "\"{}\" ({} results) :\n\n",
        products.query,
        products.results.len()
    ));

    if let Some(t) = &products.timings {
        out.push_str("Timing:\n");
        out.push_str(&format!(
            "   Total: {} ms | Embed: {} ms | Search: {} ms\n",
            t.total_ms, t.embed_ms, t.search_ms
        ));
        if let Some(rerank) = t.rerank_ms {
            out.push_str(&format!("   Reranking: {rerank} ms\n"));
        }
        out.push('\n');
    }

    if products.results.is_empty() {
        out.push_str("No matches found.\n");
        return out;
    }

    for r in &products.results {
        out.push_str(&"─".repeat(60));
        out.push('\n');
        out.push_str(&format!("{}\n", r.path));
        out.push_str(&format!(
            "   Lines {}-{} • {}\n",
            r.start_line, r.end_line, r.kind
        ));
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
            let snippet = if snippet.len() > 100 {
                format!("{}...", &snippet[..100])
            } else {
                snippet
            };
            out.push_str(&format!("   {snippet}\n"));
        }
        out.push('\n');
    }

    out
}

/// Render search results for a human reader.
pub fn search_text(
    products: &SearchProducts,
    content: bool,
    compact: bool,
    show_scores: bool,
) -> Result<()> {
    let out = search_text_value(products, content, compact, show_scores);
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Insert `schema_version` as the first key of an object value (order-preserving).
fn prepend_schema_version(value: Value) -> Value {
    let Value::Object(map) = value else {
        debug_assert!(false, "schema_version is only defined for object documents");
        return value;
    };
    let mut out = Map::with_capacity(map.len() + 1);
    out.insert("schema_version".into(), Value::from(SCHEMA_VERSION));
    out.extend(map);
    Value::Object(out)
}

/// Build the index JSON document (pure; no stdout).
pub fn index_json_value(products: &IndexProducts) -> Result<Value> {
    Ok(prepend_schema_version(serde_json::to_value(products)?))
}

/// Render index products as a single JSON document.
pub fn index_json(products: &IndexProducts) -> Result<()> {
    write_json(&index_json_value(products)?)
}

/// Render index products for a human reader.
pub fn index_text(products: &IndexProducts) -> Result<()> {
    let mut out = String::new();
    out.push_str("Index\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    out.push_str(&format!("Database: {}\n", products.database_path.display()));
    out.push_str(&format!(
        "Model:    {} ({} dims)\n",
        products.model, products.dimensions
    ));
    if products.dry_run {
        out.push_str("Mode:     dry run (nothing written)\n");
        out.push_str(&format!("Would index:  {}\n", products.files_discovered));
    } else {
        out.push_str(&format!("Discovered:   {}\n", products.files_discovered));
        let mode = if products.incremental {
            "incremental (existing database updated)"
        } else {
            "fresh (database created)"
        };
        out.push_str(&format!("Mode:         {mode}\n"));
        out.push_str(&format!("New/changed:  {}\n", products.files_indexed));
        out.push_str(&format!("Existing:     {} \n", products.files_unchanged));
        out.push_str(&format!("Removed:      {}\n", products.files_deleted));
        out.push_str(&format!("Chunks created:   {}\n", products.chunks_created));
        out.push_str(&format!("Chunks in store:  {}\n", products.chunks_in_store));
        out.push_str(&format!("FTS documents:    {}\n", products.fts_documents));
        out.push_str(&format!(
            "Store size:       {:.2} MB\n",
            products.store_bytes as f64 / (1024.0 * 1024.0)
        ));
    }
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Build the standalone `fila index show` JSON document (same keys the report's
/// `index` section carries), schema-versioned like every other document.
pub fn stats_json(products: &StatsProducts) -> Result<()> {
    let value = versioned([("index", serde_json::to_value(products)?)]);
    write_json(&value)
}

/// Render the dgrep index statistics section of the unified report.
pub fn index_stats_text(products: &StatsProducts) -> Result<()> {
    let mut out = String::new();
    out.push_str("Index Statistics\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    out.push_str(&format!(
        "Database:   {}\n",
        products.database_path.display()
    ));
    out.push_str(&format!("Chunks:     {}\n", products.chunks));
    out.push_str(&format!("Files:      {}\n", products.files));
    out.push_str(&format!(
        "Indexed:    {}\n",
        if products.indexed { "yes" } else { "no" }
    ));
    out.push_str(&format!("Dimensions: {}\n", products.dimensions));
    out.push_str(&format!(
        "Size:       {:.2} MB\n",
        products.bytes as f64 / (1024.0 * 1024.0)
    ));
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Build the report JSON document (pure; no stdout).
pub fn report_json_value(
    summary: &crate::grahm::AnalysisSummary,
    index: Option<&StatsProducts>,
) -> Result<Value> {
    Ok(versioned([
        ("summary", serde_json::to_value(summary)?),
        ("index", serde_json::to_value(index)?),
    ]))
}

/// Render the unified report summary (grahm analysis + dgrep index stats) as one JSON document.
pub fn report_json(
    summary: &crate::grahm::AnalysisSummary,
    index: Option<&StatsProducts>,
) -> Result<()> {
    write_json(&report_json_value(summary, index)?)
}

/// Build the expanded-search JSON document (pure; no stdout).
pub fn expanded_search_json_value(query: &str, hits: &[ExpandedHit]) -> Result<Value> {
    Ok(versioned([
        ("query", Value::from(query)),
        ("results", serde_json::to_value(hits)?),
    ]))
}

/// Render expanded search hits (`fila search --expand`) as one JSON document.
pub fn expanded_search_json(query: &str, hits: &[ExpandedHit]) -> Result<()> {
    write_json(&expanded_search_json_value(query, hits)?)
}

/// Build the human-readable expanded-search text (pure; no stdout).
pub fn expanded_search_text_value(hits: &[ExpandedHit], show_scores: bool) -> String {
    let mut out = String::new();
    out.push_str(&format!("({} results) :\n\n", hits.len()));

    for hit in hits {
        out.push_str(&"─".repeat(60));
        out.push('\n');
        out.push_str(&format!("{}\n", hit.result.path));
        out.push_str(&format!(
            "   Lines {}-{} • {}\n",
            hit.result.start_line, hit.result.end_line, hit.result.kind
        ));
        if show_scores {
            out.push_str(&format!("   Score: {:.3}\n", hit.result.score));
        }

        match &hit.context {
            None => out.push_str("   (no graph context for this location)\n"),
            Some(ctx) => {
                out.push_str(&format!(
                    "   Symbol: {} [{}] (blast radius {})\n",
                    ctx.symbol.qualified_name, ctx.symbol.kind, ctx.symbol.blast_radius
                ));
                if !ctx.callers.is_empty() {
                    let names: Vec<_> = ctx.callers.iter().map(|n| n.name.as_str()).collect();
                    out.push_str(&format!("   Called by: {}\n", names.join(", ")));
                }
                if !ctx.callees.is_empty() {
                    let names: Vec<_> = ctx.callees.iter().map(|n| n.name.as_str()).collect();
                    out.push_str(&format!("   Calls: {}\n", names.join(", ")));
                }
                if !ctx.siblings.is_empty() {
                    let names: Vec<_> = ctx.siblings.iter().map(|n| n.name.as_str()).collect();
                    out.push_str(&format!("   Siblings: {}\n", names.join(", ")));
                }
                if let Some(parent) = &ctx.parent {
                    out.push_str(&format!("   In: {}\n", parent.qualified_name));
                }
                if let Some(file) = &ctx.file {
                    if !file.imports.is_empty() {
                        out.push_str(&format!("   File imports: {}\n", file.imports.join(", ")));
                    }
                }
            }
        }
        out.push('\n');
    }

    out
}

/// Render expanded search hits for a human reader.
pub fn expanded_search_text(hits: &[ExpandedHit], show_scores: bool) -> Result<()> {
    let out = expanded_search_text_value(hits, show_scores);
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Build the trace JSON document (pure; no stdout).
pub fn trace_json_value(products: &TraceProducts) -> Result<Value> {
    Ok(prepend_schema_version(serde_json::to_value(products)?))
}

// ---------------------------------------------------------------------------
// Model documents (`fila model`)
// ---------------------------------------------------------------------------

/// Build the model-list JSON document (pure; no stdout).
pub fn model_list_json_value(
    cache_dir: &std::path::Path,
    offline: bool,
    entries: &[ModelEntry],
) -> Value {
    let models: Vec<Value> = entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "name": e.kind.name(),
                "repo": e.kind.repo(),
                "kind": match e.kind { ModelKind::Embed(_) => "embedding", ModelKind::Reranker(_) => "reranker" },
                "dimensions": e.kind.dimensions(),
                "quantized": matches!(e.kind, ModelKind::Embed(m) if m.is_quantized()),
                "cached": e.cached,
                "bytes": e.bytes,
            })
        })
        .collect();
    versioned([
        ("cache_dir", Value::from(cache_dir.display().to_string())),
        ("offline", Value::from(offline)),
        ("models", Value::Array(models)),
    ])
}

/// Render the model list as one JSON document on stdout.
pub fn model_list_json(
    cache_dir: &std::path::Path,
    offline: bool,
    entries: &[ModelEntry],
) -> Result<()> {
    write_json(&model_list_json_value(cache_dir, offline, entries))
}

/// Render the model list for a human reader.
pub fn model_list_text(cache_dir: &std::path::Path, entries: &[ModelEntry]) -> Result<()> {
    let mut out = String::new();
    out.push_str("Models\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    out.push_str(&format!("Cache: {}\n\n", cache_dir.display()));
    out.push_str(&format!(
        "{:<22} {:<9} {:>5} {:<10} {:<9} {}\n",
        "NAME", "KIND", "DIMS", "QUANTIZED", "CACHED", "REPO"
    ));
    for e in entries {
        out.push_str(&format!(
            "{:<22} {:<9} {:>5} {:<10} {:<9} {}\n",
            e.kind.name(),
            match e.kind {
                ModelKind::Embed(_) => "embedding",
                ModelKind::Reranker(_) => "reranker",
            },
            e.kind
                .dimensions()
                .map(|d| d.to_string())
                .unwrap_or_else(|| "-".into()),
            if matches!(e.kind, ModelKind::Embed(m) if m.is_quantized()) {
                "yes"
            } else {
                "no"
            },
            if e.cached { "yes" } else { "no" },
            e.kind.repo(),
        ));
    }
    out.push_str("\nDownload with: fila model download <name>\n");
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// Build the model-download JSON document (pure; no stdout).
pub fn model_download_json_value(model: &str, cache_dir: &std::path::Path, bytes: u64) -> Value {
    versioned([
        ("model", Value::from(model)),
        ("cache_dir", Value::from(cache_dir.display().to_string())),
        ("bytes", Value::from(bytes)),
    ])
}

/// Render the model-download result as one JSON document on stdout.
pub fn model_download_json(model: &str, cache_dir: &std::path::Path, bytes: u64) -> Result<()> {
    write_json(&model_download_json_value(model, cache_dir, bytes))
}

/// Render the model-download result for a human reader.
pub fn model_download_text(model: &str, cache_dir: &std::path::Path, bytes: u64) -> Result<()> {
    println!("Downloaded {model}");
    println!("Cache: {}", cache_dir.display());
    println!("Size:  {:.2} MB", bytes as f64 / (1024.0 * 1024.0));
    Ok(())
}

/// Build the `config show` JSON document (pure; no stdout).
///
/// Every effective key carries its value plus a per-key `source`
/// (`default` or `config`); `config_file` is `null` when discovery found no
/// `fila.toml`. CLI flags are resolved by the caller (Stage 4); they never
/// reach this document because `config show` accepts no overrides.
pub fn config_show_json_value(
    config: &FilaConfig,
    config_file: Option<&std::path::Path>,
    env: &EnvSources,
) -> Value {
    // Precedence: environment > fila.toml > built-in default.
    let source = |file: bool| {
        if env.active {
            "env"
        } else if file {
            "config"
        } else {
            "default"
        }
    };
    let key = |value: Value, src: &str| serde_json::json!({ "value": value, "source": src });
    let file = config_file.is_some();
    versioned([
        (
            "config_file",
            Value::from(config_file.map(|p| p.display().to_string())),
        ),
        (
            // The fila.toml schema version, distinct from the document's
            // own `schema_version` (the render contract, inserted first).
            "config_schema_version",
            key(Value::from(config.schema_version.as_str()), source(file)),
        ),
        (
            "scanner",
            plain([
                (
                    "follow_symlinks",
                    key(Value::from(config.scanner.follow_symlinks), source(file)),
                ),
                (
                    "max_file_size_mb",
                    key(Value::from(config.scanner.max_file_size_mb), source(file)),
                ),
                (
                    "calculate_hashes",
                    key(Value::from(config.scanner.calculate_hashes), source(file)),
                ),
                (
                    "exclusions",
                    plain([
                        (
                            "directories",
                            key(
                                Value::from(config.scanner.exclusions.directories.clone()),
                                source(file),
                            ),
                        ),
                        (
                            "files",
                            key(
                                Value::from(config.scanner.exclusions.files.clone()),
                                source(file),
                            ),
                        ),
                        (
                            "extensions",
                            key(
                                Value::from(config.scanner.exclusions.extensions.clone()),
                                source(file),
                            ),
                        ),
                    ]),
                ),
            ]),
        ),
        (
            "index",
            plain([
                (
                    "model",
                    key(Value::from(config.index.model.as_deref()), source(file)),
                ),
                (
                    "enrich",
                    key(Value::from(config.index.enrich), source(file)),
                ),
                (
                    "max_file_size_mb",
                    key(Value::from(config.index.max_file_size_mb), source(file)),
                ),
                (
                    "batching_size",
                    key(Value::from(config.index.batching_size), source(file)),
                ),
                (
                    "adaptive_batch_min",
                    key(Value::from(config.index.adaptive_batch_min), source(file)),
                ),
                (
                    "adaptive_batch_factor",
                    key(
                        Value::from(config.index.adaptive_batch_factor),
                        source(file),
                    ),
                ),
            ]),
        ),
        (
            "search",
            plain([
                (
                    "max_results",
                    key(Value::from(config.search.max_results), source(file)),
                ),
                (
                    "rerank",
                    key(Value::from(config.search.rerank), source(file)),
                ),
                (
                    "rerank_top",
                    key(Value::from(config.search.rerank_top), source(file)),
                ),
                ("rrf_k", key(Value::from(config.search.rrf_k), source(file))),
                (
                    "vector_only",
                    key(Value::from(config.search.vector_only), source(file)),
                ),
            ]),
        ),
        ("env", env_json(env)),
    ])
}

/// The environment section: which env vars are set and the cache dirs they
/// resolve to. Cache dirs are out of `fila.toml` scope (env-var-driven by
/// design); they are shown here so `config show` reflects the whole effective
/// configuration.
fn env_json(env: &EnvSources) -> Value {
    plain([
        ("active", Value::from(env.active)),
        (
            "vars",
            Value::Array(
                env.vars
                    .iter()
                    .map(|(name, value)| serde_json::json!({ "name": name, "value": value }))
                    .collect(),
            ),
        ),
        (
            "state_root",
            Value::from(env.state_root.display().to_string()),
        ),
        (
            "model_cache",
            Value::from(env.model_cache.display().to_string()),
        ),
    ])
}

/// Render the effective config as one JSON document on stdout.
pub fn config_show_json(
    config: &FilaConfig,
    config_file: Option<&std::path::Path>,
    env: &EnvSources,
) -> Result<()> {
    write_json(&config_show_json_value(config, config_file, env))
}

/// Render the effective config for a human reader: every key with its source.
///
/// `config_file` is `None` when discovery found no `fila.toml`; every key
/// then comes from built-in defaults. A file was found but some keys are
/// absent from it: those keys still show `default` (the file did not set
/// them).
pub fn config_show_text(
    config: &FilaConfig,
    config_file: Option<&std::path::Path>,
    env: &EnvSources,
) -> Result<()> {
    let mut out = String::new();
    out.push_str("Configuration\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    match config_file {
        Some(path) => out.push_str(&format!("Source: {}\n\n", path.display())),
        None => out.push_str("Source: built-in defaults (no fila.toml found)\n\n"),
    }
    // Precedence: environment > fila.toml > built-in default.
    let source = if env.active {
        "env"
    } else if config_file.is_some() {
        "config"
    } else {
        "default"
    };
    config_show_section(
        &mut out,
        "scanner",
        &[
            (
                "follow_symlinks",
                config.scanner.follow_symlinks.to_string(),
            ),
            (
                "max_file_size_mb",
                config.scanner.max_file_size_mb.to_string(),
            ),
            (
                "calculate_hashes",
                config.scanner.calculate_hashes.to_string(),
            ),
            (
                "exclusions.directories",
                join_list(&config.scanner.exclusions.directories),
            ),
            (
                "exclusions.files",
                join_list(&config.scanner.exclusions.files),
            ),
            (
                "exclusions.extensions",
                join_list(&config.scanner.exclusions.extensions),
            ),
        ],
        source,
    );
    config_show_section(
        &mut out,
        "index",
        &[
            (
                "model",
                config
                    .index
                    .model
                    .as_deref()
                    .map(|m| {
                        dgrep::embed::ModelType::parse(m)
                            .map(|t| t.name().to_string())
                            .unwrap_or_else(|| m.to_string())
                    })
                    .unwrap_or_else(|| "<default>".into()),
            ),
            ("enrich", config.index.enrich.to_string()),
            (
                "max_file_size_mb",
                config.index.max_file_size_mb.to_string(),
            ),
            (
                "batching_size",
                config
                    .index
                    .batching_size
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "<adaptive>".into()),
            ),
            (
                "adaptive_batch_min",
                config.index.adaptive_batch_min.to_string(),
            ),
            (
                "adaptive_batch_factor",
                config.index.adaptive_batch_factor.to_string(),
            ),
        ],
        source,
    );
    config_show_section(
        &mut out,
        "search",
        &[
            ("max_results", config.search.max_results.to_string()),
            ("rerank", config.search.rerank.to_string()),
            ("rerank_top", config.search.rerank_top.to_string()),
            ("rrf_k", format!("{:.1}", config.search.rrf_k)),
            ("vector_only", config.search.vector_only.to_string()),
        ],
        source,
    );
    out.push_str("[env]\n");
    if env.active {
        out.push_str("  (env vars override file/default values above)\n");
    } else {
        out.push_str("  (no filament env vars set)\n");
    }
    for (name, value) in &env.vars {
        out.push_str(&format!("  {name} = {value}\n"));
    }
    out.push_str(&format!("  state_root   = {}\n", env.state_root.display()));
    out.push_str(&format!("  model_cache  = {}\n", env.model_cache.display()));
    out.push('\n');
    if config_file.is_some() {
        out.push_str(
            "\nEdit the file above to change settings; `fila config init` completes\n\
             missing keys (existing values are kept; `--force` regenerates from defaults).\n",
        );
    } else {
        out.push_str("\nRun `fila config init` to write a fila.toml with these defaults.\n");
    }
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

/// One `[section]` block of the text config view.
fn config_show_section(out: &mut String, section: &str, keys: &[(&str, String)], source: &str) {
    out.push_str(&format!("[{section}]\n"));
    let width = keys.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    for (key, value) in keys {
        out.push_str(&format!("  {key:<width$} = {value}  ({source})\n"));
    }
    out.push('\n');
}

/// Render `init`/`show`-style file paths compactly in the text view.
fn join_list(items: &[String]) -> String {
    if items.is_empty() {
        "<empty>".to_string()
    } else {
        items.join(", ")
    }
}

/// Comma-separated kind names for the trace header's `Via:` line, in
/// [`EdgeKind::PARSEABLE`] order so output does not depend on hash iteration.
/// The set is never empty (`parse_via` rejects an empty selection; the default
/// traversal kinds always contain at least one parseable kind).
fn via_list(via: &HashSet<EdgeKind>) -> String {
    EdgeKind::PARSEABLE
        .iter()
        .filter(|k| via.contains(k))
        .map(|k| k.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// Render trace products as one JSON document.
pub fn trace_json(products: &TraceProducts) -> Result<()> {
    write_json(&trace_json_value(products)?)
}

/// Write one JSON document as a single line on stdout.
pub fn write_json(value: &Value) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{value}")?;
    Ok(())
}

/// Render trace products as text for a human reader.
///
/// The active edge-kind filter is always printed: `via` when the user set one,
/// otherwise the default traversal kinds the run actually follows. Pure core;
/// [`trace_text`] writes it to stdout.
pub fn trace_text_value(products: &TraceProducts, via: Option<&HashSet<EdgeKind>>) -> String {
    let mut out = String::new();
    out.push_str("Trace\n");
    out.push_str(&"=".repeat(60));
    out.push('\n');
    out.push_str(&format!("Query: \"{}\"\n\n", products.query));
    let effective = via.cloned().unwrap_or_else(default_traversal_kinds);
    out.push_str(&format!("Via: {}\n\n", via_list(&effective)));

    if products.seeds.is_empty() {
        out.push_str("No seeds resolved to graph nodes.\n");
        return out;
    }

    out.push_str("Seeds:\n");
    for seed in &products.seeds {
        out.push_str(&format!(
            "  [{}] {} ({}) — {} direct dependent(s), {} impacted total\n",
            seed.origin,
            seed.name,
            seed.kind,
            seed.direct_dependents.len(),
            seed.total_impacted
        ));
        out.push_str(&format!("       {}\n", seed.label));
        for dep in seed.direct_dependents.iter().take(5) {
            out.push_str(&format!(
                "       ← {} ({})\n",
                dep.name,
                dep.path.as_deref().unwrap_or("?")
            ));
        }
    }
    out.push('\n');

    out.push_str(&format!(
        "Required by ({} nodes) :\n",
        products.required_by.len()
    ));
    write_trace_section(&mut out, &products.required_by);
    out.push('\n');

    out.push_str(&format!(
        "Depends on ({} nodes) :\n",
        products.depends_on.len()
    ));
    write_trace_section(&mut out, &products.depends_on);

    out
}

/// Flat table, capped at 20 nodes: one line per reaching edge kind, columns
/// `kind depth name [path]`. Nodes with no via kinds (seeds) print a blank
/// kind and depth column.
fn write_trace_section(out: &mut String, nodes: &[ImpactedNode]) {
    let shown = &nodes[..nodes.len().min(20)];
    let kind_w = shown
        .iter()
        .flat_map(|n| n.via.iter())
        .map(|e| e.kind.len())
        .max()
        .unwrap_or(4)
        .max("kind".len());
    let depth_w = shown
        .iter()
        .map(|n| n.depth.to_string().len())
        .max()
        .unwrap_or(5)
        .max("depth".len());
    out.push_str(&format!(
        "  {kind:<kind_w$}  {depth:<depth_w$} name [path]\n",
        kind = "kind",
        depth = "depth",
    ));
    for node in shown {
        let result = match node.path.as_deref() {
            Some(p) => format!("{} [{}]", node.name, p),
            None => node.name.clone(),
        };
        if node.via.is_empty() {
            out.push_str(&format!(
                "  {kind:<kind_w$}  {depth:<depth_w$} {result}\n",
                kind = "",
                depth = "",
            ));
            continue;
        }
        for edge in &node.via {
            out.push_str(&format!(
                "  {kind:<kind_w$}  {depth:<depth_w$} {result}\n",
                kind = edge.kind,
                depth = edge.depth,
            ));
        }
    }
    if nodes.len() > 20 {
        out.push_str(&format!("  ... {} more\n", nodes.len() - 20));
    }
}

/// Render trace products for a human reader on stdout.
///
/// `via` is the active edge-kind filter; when `None` the default traversal kinds
/// are printed, so the header always reflects what the traversal followed.
pub fn trace_text(products: &TraceProducts, via: Option<&HashSet<EdgeKind>>) -> Result<()> {
    let out = trace_text_value(products, via);
    io::stdout().write_all(out.as_bytes())?;
    Ok(())
}
