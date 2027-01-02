// SPDX-License-Identifier: blessing
//! grahm-backed commands: `analyze`/`arch` as a data-returning function.
//!
//! [`analyze`] runs the grahm pipeline and returns the products in memory; writing
//! reports to disk is a separate, explicit [`dump`] call (via `grahm::reporting`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use grahm::analysis::run_repository_analysis;
use grahm::architecture::{ArchitectureAnalysisBundle, ArchitectureEngine};
use grahm::models::RepositoryReport;
use grahm::reporting::{
    dispatch_architecture_reports, dispatch_reports, generate_json_report,
    generate_markdown_report, print_terminal_report,
};

use crate::config::{FilaConfig, GrahmConfig};

/// Inputs for [`analyze`]; mirrors `grahm`'s scan flags minus rendering concerns.
pub struct ScanRequest {
    /// Target repository path.
    pub repository: PathBuf,
    /// Explicit `fila.toml` path; discovered from the repo when `None`.
    pub config: Option<PathBuf>,
    /// Keep only files under this path prefix (after `./` trim).
    pub filter_path: Option<String>,
    /// Keep only files matching these glob patterns (OR'd).
    pub filter_glob: Vec<String>,
    /// Skip BLAKE3 file fingerprinting.
    pub no_hash: bool,
    /// Follow symlinks during the scan (off by default for security).
    pub follow_symlinks: bool,
    /// Also run the deep analysis (AST, symbols, graph).
    pub arch: bool,
}

impl ScanRequest {
    /// A request scanning `repository` with default options.
    pub fn new(repository: impl Into<PathBuf>) -> Self {
        Self {
            repository: repository.into(),
            config: None,
            filter_path: None,
            filter_glob: Vec::new(),
            no_hash: false,
            follow_symlinks: false,
            arch: false,
        }
    }
}

/// In-memory products of [`analyze`], available before any dump.
pub struct AnalysisProducts {
    /// Effective configuration (defaults + repo `fila.toml` + CLI overrides).
    pub config: GrahmConfig,
    /// The `fila.toml` as loaded, plus its path when a file was found.
    ///
    /// This is the file/default value; scan flags (`--no-hash`,
    /// `--follow-symlinks`) mutate [`AnalysisProducts::config`] only, and the
    /// result filters (`--filter-path`, `--filter-glob`) only shape
    /// [`AnalysisProducts::report`], so this field reflects neither.
    pub fila_config: Option<(FilaConfig, Option<PathBuf>)>,
    /// Canonical repository root the products describe.
    pub repository: PathBuf,
    /// Stage 01 report; always present.
    pub report: RepositoryReport,
    /// Stage 02 architecture bundle; present when `ScanRequest::arch` was set.
    pub architecture: Option<ArchitectureAnalysisBundle>,
}

/// Compact machine-readable summary of [`AnalysisProducts`], for `--format json`.
#[derive(Debug, Serialize)]
pub struct AnalysisSummary {
    pub repository: String,
    pub total_files: usize,
    pub total_bytes: u64,
    pub languages: Vec<LanguageSummary>,
    pub frameworks: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub architecture: Option<ArchitectureSummary>,
}

/// Per-language file/byte counts.
#[derive(Debug, Serialize)]
pub struct LanguageSummary {
    pub language: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

/// Architecture highlights for the summary.
#[derive(Debug, Serialize)]
pub struct ArchitectureSummary {
    pub symbols: usize,
    pub graph_nodes: usize,
    pub graph_edges: usize,
}

/// Validate inputs, load configuration, and run the grahm analysis pipeline.
///
/// Touches no stdout and writes no files; see [`dump`] for that.
pub async fn analyze(req: &ScanRequest) -> Result<AnalysisProducts> {
    if !req.repository.exists() {
        anyhow::bail!("path '{}' does not exist", req.repository.display());
    }
    if !req.repository.is_dir() {
        anyhow::bail!(
            "'{}' is not a directory; repository analysis requires one",
            req.repository.display()
        );
    }
    let repository = req
        .repository
        .canonicalize()
        .with_context(|| format!("could not resolve '{}'", req.repository.display()))?;

    // Both paths parse the full `fila.toml` schema and fail loudly on a broken
    // file; discovery falls back to defaults only when no file exists.
    let (fila_config, config_file) = match &req.config {
        Some(path) => {
            let cfg = FilaConfig::load_from_path(path)
                .with_context(|| format!("could not load config '{}'", path.display()))?;
            (cfg, Some(path.clone()))
        }
        None => {
            let (cfg, found) = FilaConfig::find_or_error(&repository).with_context(|| {
                format!("could not load config for '{}'", req.repository.display())
            })?;
            (cfg, found)
        }
    };
    let mut config = fila_config.to_grahm();
    if req.no_hash {
        config.scanner.calculate_hashes = false;
    }
    if req.follow_symlinks {
        config.scanner.follow_symlinks = true;
    }

    // Compile globs before any analysis work: a bad pattern must not cost a scan.
    let glob_set = crate::dgrep::build_glob_set(&req.filter_glob)?;

    let mut report = run_repository_analysis(&repository, config.clone())?;
    crate::grahm_filter::filter_report(&mut report, req.filter_path.as_deref(), glob_set.as_ref())?;
    let architecture = if req.arch {
        let bundle = ArchitectureEngine::new().analyze(&repository, &report)?;
        Some(bundle)
    } else {
        None
    };

    Ok(AnalysisProducts {
        config,
        fila_config: Some((fila_config, config_file)),
        repository,
        report,
        architecture,
    })
}

/// Where a report artifact should go: stdout or a directory on disk.
pub enum ReportTarget<'a> {
    /// Print to the terminal (the `text` format).
    Stdout,
    /// Write `grahm::reporting` artifacts into this directory.
    Directory(&'a Path),
}

/// Render or dump products. This is the only presentation/disk-writing step.
pub async fn dump(products: &AnalysisProducts, target: ReportTarget<'_>) -> Result<()> {
    match target {
        ReportTarget::Stdout => {
            print_terminal_report(&products.report);
            if let Some(bundle) = &products.architecture {
                grahm::reporting::terminal::print_architecture_report(&bundle.report);
            }
        }
        ReportTarget::Directory(dir) => {
            dispatch_reports(
                &products.report,
                grahm::reporting::OutputFormat::All,
                Some(dir),
            )?;
            if let Some(bundle) = &products.architecture {
                dispatch_architecture_reports(
                    bundle,
                    grahm::reporting::OutputFormat::All,
                    Some(dir),
                )?;
            }
        }
    }
    Ok(())
}

/// Serialize the Stage 01 report as JSON (to stdout or `file`, `None` = stdout).
pub async fn dump_report_json(products: &AnalysisProducts, file: Option<&Path>) -> Result<String> {
    let json = generate_json_report(&products.report, file)?;
    if file.is_none() {
        println!("{json}");
    }
    Ok(json)
}

/// Serialize the Stage 01 report as Markdown (to stdout or `file`, `None` = stdout).
pub async fn dump_report_markdown(
    products: &AnalysisProducts,
    file: Option<&Path>,
) -> Result<String> {
    let md = generate_markdown_report(&products.report, file)?;
    if file.is_none() {
        println!("{md}");
    }
    Ok(md)
}

/// Build the compact summary used by `--format json` for `analyze`.
pub fn summarize(products: &AnalysisProducts) -> AnalysisSummary {
    AnalysisSummary {
        repository: products.report.repository.name.clone(),
        total_files: products.report.statistics.total_files,
        total_bytes: products.report.statistics.total_bytes,
        languages: products
            .report
            .languages
            .iter()
            .map(|l| LanguageSummary {
                language: l.language.clone(),
                file_count: l.file_count,
                total_bytes: l.total_bytes,
            })
            .collect(),
        frameworks: products
            .report
            .frameworks
            .iter()
            .map(|f| f.name.clone())
            .collect(),
        architecture: products
            .architecture
            .as_ref()
            .map(|bundle| ArchitectureSummary {
                symbols: bundle.symbol_index.len(),
                graph_nodes: bundle.graph_export.summary.total_nodes,
                graph_edges: bundle.graph_export.summary.total_edges,
            }),
    }
}
