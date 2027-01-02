// SPDX-License-Identifier: blessing
//! `fila` binary entry point: parse args, call the library, render once.
//! 怀着感激之情，
//! 我们一起唱歌
//! Together we sing.
//! eeeeeeeeeeeeeeeeeeeeeee aoup aoup aoup aoup eeeeeeeeeeeeeeeeeeeeeee aoup aoup aoup aoup aoup aoup aoup aoup aoup

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

use clap::Parser;
use fila_cli::cli::{
    Cli, Command, ConfigAction, ConfigArgs, IndexAction, IndexArgs, IndexInitArgs, IndexShowArgs,
    ModelAction, ModelArgs, OutputFormat, ReportArgs, SearchArgs,
};
use fila_cli::grahm::{self, ScanRequest};
use std::collections::HashSet;
use std::str::FromStr;
// `dgrep` below is shadowed by `fila_cli::dgrep`; the crate path is explicit.
use ::dgrep::embed::ModelType;
use ::dgrep::output as dgrep_output;
use ::dgrep::paths::Paths;
use fila_cli::config::{self as fila_config, EnvSources, FilaConfig};
use fila_cli::dgrep::{self, IndexRequest, SearchRequest, StatsProducts};
use fila_cli::model::{self, ModelKind};
use fila_cli::render;
use fila_cli::resolution;
use fila_cli::unify;

/// Initialize tracing once; skipped entirely for `--format json` and `--quiet`.
fn init_logging(verbose: bool, quiet: bool, format: OutputFormat) {
    if quiet || format == OutputFormat::Json {
        return;
    }
    let filter = if verbose {
        EnvFilter::new("info")
    } else {
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"))
    };
    let _ = tracing_subscriber::registry()
        .with(
            fmt::layer()
                .with_writer(std::io::stderr)
                .with_target(false)
                .compact(),
        )
        .with(filter)
        .try_init();
}

/// Belt-and-suspenders offline flag: a no-op in hf-hub 0.5.0 (which has no
/// offline mode), but a hard guarantee if a future hf-hub honors it. The real
/// enforcement is the cache preflight inside the data layer
/// (`dgrep::index`/`search`, which know the resolved model).
fn set_offline_flag() {
    unsafe { std::env::set_var("HF_HUB_OFFLINE", "1") };
}

/// Print a subcommand's help and exit 2 (clap's usage-error convention).
fn print_help_and_exit(sub: &str) -> ExitCode {
    let mut cmd = <Cli as clap::CommandFactory>::command();
    let Some(sc) = cmd.find_subcommand_mut(sub) else {
        eprintln!("error: unknown subcommand '{sub}'");
        return ExitCode::FAILURE;
    };
    let _ = sc.print_help();
    ExitCode::from(2)
}

#[tokio::main]
async fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().collect();
    if raw.len() == 2 && raw[1] == "search" {
        return print_help_and_exit("search");
    }
    let cli = Cli::parse_from(raw);

    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    let format = match &cli.command {
        Command::Search(a) => a.format,
        Command::Index(a) => a.format(),
        Command::Report(a) => a.format,
        Command::Config(a) => a.format(),
        Command::Model(a) => a.format,
    };
    let logging = match &cli.command {
        Command::Search(a) => &a.logging,
        Command::Index(a) => &a.logging,
        Command::Report(a) => &a.logging,
        Command::Config(a) => &a.logging,
        Command::Model(a) => &a.logging,
    };
    init_logging(logging.verbose, logging.quiet, format);
    // dgrep's `info_print!` writes progress to stdout; only the JSON document may
    // occupy stdout in machine-readable runs.
    dgrep_output::set_quiet(logging.quiet || format == OutputFormat::Json);
    dgrep_output::set_verbose(logging.verbose);

    let paths = Paths::from_env();
    match cli.command {
        Command::Search(args) => run_search(&args, &paths).await,
        Command::Index(args) => run_index(args, &paths).await,
        Command::Report(args) => run_report(&args, &paths).await,
        Command::Config(args) => run_config(args, &paths),
        Command::Model(args) => run_model(&args, &paths),
    }
}

async fn run_search(args: &SearchArgs, paths: &Paths) -> Result<()> {
    let repo = args
        .path
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    if args.format != OutputFormat::Json {
        if args.json_metadata {
            anyhow::bail!("--json-metadata applies to `--format json` only");
        }
        if args.max_bytes.is_some() {
            anyhow::bail!("--max-bytes applies to `--format json` only");
        }
    }
    // Graph-only has no retrieval stage, so there is nothing to narrow.
    if args.graph_only {
        if !args.blast {
            anyhow::bail!("--graph-only requires --blast");
        }
        if args.narrow.is_some() {
            anyhow::bail!(
                "--graph-only cannot combine with --narrow: there is no result set to narrow"
            );
        }
        if args.query.trim().is_empty() {
            anyhow::bail!("--graph-only needs a non-empty symbol name as its query");
        }
    }
    // Validate the blast options before the index is touched: a bad `--via` or
    // `--depth` should fail before any model load or query embedding.
    let via = parse_via(args.via.as_deref())?;
    let depth = blast_depth(args.depth)?;
    // Compile globs before any model work: a bad pattern must not cost an embedding.
    fila_cli::dgrep::build_glob_set(&args.filter_glob)?;
    let cfg = FilaConfig::load_for_indexing(&repo, args.config.as_deref())?;
    let effective = resolution::resolve_search(&cfg);
    set_offline_flag();
    // Read the candidate document before the index is touched: a bad document or an
    // unreadable file should fail before any model work starts.
    let candidates = match args.narrow.as_deref() {
        None => None,
        Some(target) => Some(fila_cli::candidates::CandidateSet::load(target)?),
    };
    let mut req = SearchRequest {
        query: args.query.clone(),
        sync: args.update,
        path: args.path.clone(),
        filter_path: args.filter_path.clone(),
        filter_glob: args.filter_glob.clone(),
        candidates,
        ..SearchRequest::new("")
    };
    req.max_results = args.max_results.unwrap_or(effective.max_results);
    req.rrf_k = args.rrf_k.unwrap_or(effective.rrf_k);
    req.rerank_top = args.rerank_top.unwrap_or(effective.rerank_top);
    req.rerank = args.rerank || effective.rerank;
    req.vector_only = args.vector_only || effective.vector_only;
    req.graph_only = args.graph_only;
    req.model = resolution::resolve_search_model(args.embedder.as_deref(), &cfg.index)?;
    req.max_file_size = resolution::max_file_size_bytes(cfg.index.max_file_size_mb);

    // Graph-only skips retrieval entirely: the query is a bare symbol name, and
    // the traversal output stands in for the search results.
    let graph_trace = if req.graph_only {
        Some(search_graph_only(&req, depth, via.clone()).await?)
    } else {
        None
    };
    let products = if req.graph_only {
        dgrep::SearchProducts {
            query: req.query.clone(),
            results: Vec::new(),
            timings: None,
            candidates_applied: None,
        }
    } else {
        dgrep::search(&req, paths, args.scores).await?
    };
    match args.format {
        OutputFormat::Json => {
            let blast = blast_for(args, graph_trace, &repo, &products, depth, via.clone()).await?;
            let mut doc = render::search_json_value(&products, blast.as_ref());
            if args.json_metadata {
                fila_cli::budget::keep_metadata_only(&mut doc);
            }
            if let Some(max) = args.max_bytes {
                fila_cli::budget::apply(&mut doc, max);
            }
            render::write_json(&doc)
        }
        OutputFormat::Text => {
            let blast = blast_for(args, graph_trace, &repo, &products, depth, via.clone()).await?;
            render::search_text(
                &products,
                args.content,
                args.locate,
                args.scores,
                blast.as_ref(),
                via.as_ref(),
            )
        }
    }
}

/// `-1` walks every depth; any other value is the bound.
const DEPTH_UNBOUNDED: i64 = -1;

/// Resolve `--depth`: `None` walks every depth, any other value is the bound.
fn blast_depth(depth: i64) -> Result<Option<usize>> {
    if depth < DEPTH_UNBOUNDED {
        anyhow::bail!("--depth must be -1 (all depths) or a non-negative number, got {depth}");
    }
    Ok(if depth == DEPTH_UNBOUNDED {
        None
    } else {
        Some(depth as usize)
    })
}

/// The `--blast` traversal over `products`, or `None` without the flag.
///
/// `--depth`/`--via`/`--seed-entry` require `--blast`; clap rejects them alone.
/// `depth`/`via` arrive pre-validated so a bad value fails before the search runs.
/// `graph_trace` is the pre-computed `--graph-only` traversal, if any.
async fn blast_for(
    args: &SearchArgs,
    graph_trace: Option<unify::TraceProducts>,
    repo: &Path,
    products: &dgrep::SearchProducts,
    depth: Option<usize>,
    via: Option<HashSet<::grahm::graph::EdgeKind>>,
) -> Result<Option<unify::TraceProducts>> {
    if !args.blast {
        return Ok(None);
    }
    if let Some(trace) = graph_trace {
        return Ok(Some(trace));
    }
    let products = unify::trace_from_results(
        repo,
        &products.query,
        &products.results,
        depth,
        args.seed_entry,
        via,
    )
    .await?;
    Ok(Some(products))
}

/// The `--graph-only` traversal: exact symbol-name lookup, no database, no model.
async fn search_graph_only(
    req: &SearchRequest,
    depth: Option<usize>,
    via: Option<HashSet<::grahm::graph::EdgeKind>>,
) -> Result<unify::TraceProducts> {
    let repo = req.path.clone().unwrap_or_else(|| PathBuf::from("."));
    unify::trace_from_name(&repo, &req.query, req.query.trim(), depth, via).await
}

async fn run_index(args: IndexArgs, paths: &Paths) -> Result<()> {
    match args.action {
        IndexAction::Init(args) => run_index_init(args, paths).await,
        IndexAction::Show(args) => run_index_show(args, paths).await,
    }
}

async fn run_index_init(args: IndexInitArgs, paths: &Paths) -> Result<()> {
    let repo = args
        .path
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let cfg = FilaConfig::load_for_indexing(&repo, args.config.as_deref())?;
    let effective = resolution::resolve_index(args.embedder.as_deref(), &cfg)?;
    set_offline_flag();
    if args.force {
        wipe_existing_index(&repo, args.global, paths)?;
    } else if existing_index(&repo, args.global, paths)? {
        anyhow::bail!(
            "an index already exists for '{}'; run `fila index init --force` to wipe \
             and re-index from scratch",
            repo.display()
        );
    }
    let req = IndexRequest {
        path: args.path.clone(),
        dry_run: args.dry_run,
        global: args.global,
        model: effective.model,
        enrich: effective.enrich,
        max_file_size: resolution::max_file_size_bytes(effective.max_file_size_mb),
        batch: effective.batch,
    };

    let products = dgrep::index(&req, paths).await?;
    match args.format {
        OutputFormat::Json => render::index_json(&products),
        OutputFormat::Text => render::index_text(&products),
    }
}

/// The store `index init` would read or write: the global store when `--global`,
/// else `<repo>/.fila.db`.
fn target_db_path(repo: &Path, global: bool, paths: &Paths) -> Result<PathBuf> {
    let canonical = repo
        .canonicalize()
        .with_context(|| format!("path '{}' does not exist", repo.display()))?;
    Ok(if global {
        paths.global_db_path(&canonical)
    } else {
        ::dgrep::paths::local_db_path(&canonical)
    })
}

fn existing_index(repo: &Path, global: bool, paths: &Paths) -> Result<bool> {
    Ok(target_db_path(repo, global, paths)?.exists())
}

/// Wipe the target store after a y/N confirmation, then clean the global
/// registry mapping. The prompt requires a TTY (stdin and stdout); non-interactive
/// runs hard-error instead of blocking or polluting a machine-readable stdout.
fn wipe_existing_index(repo: &Path, global: bool, paths: &Paths) -> Result<()> {
    use std::io::{self, IsTerminal, Write};
    let db_path = target_db_path(repo, global, paths)?;
    if !db_path.exists() {
        return Ok(());
    }
    if io::stdin().is_terminal() {
        print!(
            "Wipe the index at '{}' and re-index from scratch? (y/N): ",
            db_path.display()
        ); // quiet-exception: interactive prompt
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        if !matches!(input.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            anyhow::bail!("wipe cancelled; the existing index was left untouched");
        }
    } else {
        anyhow::bail!(
            "refusing to wipe '{}' without a terminal; re-run interactively to confirm",
            db_path.display()
        );
    }
    std::fs::remove_dir_all(&db_path)
        .with_context(|| format!("could not remove the index at '{}'", db_path.display()))?;
    if global {
        ::dgrep::index::cleanup_project_mappings(paths, &[db_path])?;
    }
    Ok(())
}

async fn run_index_show(args: IndexShowArgs, paths: &Paths) -> Result<()> {
    let repo = args
        .path
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let products = dgrep::stats(Some(repo), paths).await?;
    match args.format {
        OutputFormat::Json => render::stats_json(&products),
        OutputFormat::Text => render::index_stats_text(&products),
    }
}

/// Resolve `--via` into the set of edge kinds the traversal may follow.
///
/// `None` keeps the default (every kind except `contains`). An empty list is an
/// error rather than "follow nothing", which would silently print empty results.
fn parse_via(raw: Option<&str>) -> Result<Option<HashSet<::grahm::graph::EdgeKind>>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let mut kinds = HashSet::new();
    for part in raw.split(',') {
        let name = part.trim();
        if name.is_empty() {
            anyhow::bail!("--via contains an empty entry; list comma-separated kinds");
        }
        kinds.insert(
            ::grahm::graph::EdgeKind::from_str(name)
                .with_context(|| format!("invalid --via entry '{name}'"))?,
        );
    }
    if kinds.is_empty() {
        anyhow::bail!("--via selected no edge kinds; the traversal would follow nothing");
    }
    Ok(Some(kinds))
}

fn run_config(args: ConfigArgs, paths: &Paths) -> Result<()> {
    match args.action {
        ConfigAction::Init(args) => {
            let target = args.path.unwrap_or_else(|| PathBuf::from("."));
            let (path, outcome) =
                fila_config::init_default(&target, args.force).with_context(|| {
                    format!("could not initialize config in '{}'", target.display())
                })?;
            let action = match outcome {
                fila_config::InitOutcome::Created => "Wrote",
                fila_config::InitOutcome::Merged => "Completed missing keys in",
                fila_config::InitOutcome::Regenerated => "Regenerated",
            };
            println!("{action} {}", path.display());
            Ok(())
        }
        ConfigAction::Show(args) => {
            let repo = args.path.unwrap_or_else(|| PathBuf::from("."));
            let (cfg, config_file) = FilaConfig::find_or_error(&repo)
                .with_context(|| format!("could not load config for '{}'", repo.display()))?;
            let env = EnvSources::from_environment(paths);
            match args.format {
                OutputFormat::Json => render::config_show_json(&cfg, config_file.as_deref(), &env),
                OutputFormat::Text => {
                    print!(
                        "{}",
                        render::config_section_text(&cfg, config_file.as_deref(), &env)
                    );
                    Ok(())
                }
            }
        }
    }
}

fn run_model(args: &ModelArgs, paths: &Paths) -> Result<()> {
    let format = args.format;
    match &args.action {
        ModelAction::Init { force } => {
            let kind = resolve_model_kind(None)?;
            if *force {
                model::remove_cached(&kind, paths)?;
            }
            let model_name = kind.name();
            let (cache_dir, bytes) = model::download(kind, paths)?;
            match format {
                OutputFormat::Json => render::model_download_json(model_name, &cache_dir, bytes),
                OutputFormat::Text => render::model_download_text(model_name, &cache_dir, bytes),
            }
        }
        ModelAction::Show { locate } => {
            if *locate {
                let cache_dir = model::effective_cache_dir(paths);
                return match format {
                    OutputFormat::Json => render::model_locate_json(&cache_dir),
                    OutputFormat::Text => {
                        println!("{}", cache_dir.display());
                        Ok(())
                    }
                };
            }
            let entries = model::list(paths)?;
            // Set by `set_offline_flag` for hub
            match format {
                OutputFormat::Json => render::model_list_json(
                    &model::effective_cache_dir(paths),
                    std::env::var_os("HF_HUB_OFFLINE").is_some(),
                    &entries,
                ),
                OutputFormat::Text => {
                    render::model_list_text(&model::effective_cache_dir(paths), &entries)
                }
            }
        }
        ModelAction::Download { name } => {
            let kind = resolve_model_kind(name.as_deref())?;
            let model_name = kind.name();
            let (cache_dir, bytes) = model::download(kind, paths)?;
            match format {
                OutputFormat::Json => render::model_download_json(model_name, &cache_dir, bytes),
                OutputFormat::Text => render::model_download_text(model_name, &cache_dir, bytes),
            }
        }
    }
}

/// Resolve a `fila model download` name; no argument means the default embedding model.
fn resolve_model_kind(name: Option<&str>) -> Result<ModelKind> {
    match name {
        None => Ok(ModelKind::embed(ModelType::default())),
        Some(name) => ModelKind::from_name(name).ok_or_else(|| {
            let valid: Vec<&str> = ModelKind::all().iter().map(|k| k.name()).collect();
            anyhow::anyhow!("unknown model '{name}'; valid models: {}", valid.join(", "))
        }),
    }
}

/// Index statistics for the unified report; `None` when no index exists for the repo.
async fn index_stats(repo: &Path, paths: &Paths) -> Option<StatsProducts> {
    match dgrep::stats(Some(repo.to_path_buf()), paths).await {
        Ok(products) => Some(products),
        Err(err) => {
            tracing::debug!("no dgrep index stats for {}: {err:#}", repo.display());
            None
        }
    }
}

async fn run_report(args: &ReportArgs, paths: &Paths) -> Result<()> {
    let req = ScanRequest {
        repository: args.path.clone().unwrap_or_else(|| PathBuf::from(".")),
        config: args.config.clone(),
        filter_path: args.filter_path.clone(),
        filter_glob: args.filter_glob.clone(),
        no_hash: args.no_hash,
        follow_symlinks: args.follow_symlinks,
        arch: true,
    };

    let products = grahm::analyze(&req).await?;
    let index = if args.no_index {
        None
    } else {
        index_stats(&products.repository, paths).await
    };
    let (config, config_file) = products
        .fila_config
        .as_ref()
        .map(|(cfg, file)| (cfg, file.clone()))
        .expect("analyze always produces a config");
    let env = EnvSources::from_environment(paths);

    match args.format {
        OutputFormat::Json => {
            if let Some(dir) = &args.dir {
                std::fs::create_dir_all(dir)?;
                grahm::dump(&products, grahm::ReportTarget::Directory(dir)).await?;
            }
            render::report_json(
                &grahm::summarize(&products),
                index.as_ref(),
                config,
                config_file.as_deref(),
                &env,
            )
        }
        OutputFormat::Text => {
            if let Some(dir) = &args.dir {
                std::fs::create_dir_all(dir)?;
                grahm::dump(&products, grahm::ReportTarget::Directory(dir)).await?;
            } else {
                grahm::dump(&products, grahm::ReportTarget::Stdout).await?;
                match &index {
                    Some(products) => render::index_stats_text(products)?,
                    None => {
                        println!("Index statistics: none (no dgrep index for this repository)")
                    }
                }
            }
            print!(
                "{}",
                render::config_section_text(config, config_file.as_deref(), &env)
            );
            Ok(())
        }
    }
}
