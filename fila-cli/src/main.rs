//! `fila` binary entry point: parse args, call the library, render once.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

use fila_cli::grahm::{self, ScanRequest};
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

#[derive(Parser, Debug)]
#[command(name = "fila", version, about = "filament ultralight code analysis")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Output/logging flags shared by every subcommand, listed last in each.
#[derive(Args, Debug)]
struct LoggingArgs {
    /// Verbose diagnostic logging on stderr
    #[arg(short, long, global = true)]
    verbose: bool,

    /// Suppress non-essential output (always on if `--format json`)
    #[arg(short, long, global = true)]
    quiet: bool,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Search an indexed codebase using natural language.
    /// Methodology: Query embedding → Vector search → BM25 search → RRF fusion → (Optional) Reranking
    Search(SearchArgs),

    /// Build, inspect, or reset the semantic index for a repository
    Index(IndexArgs),

    /// Repository report: structure, architecture graph, and index statistics
    Report(ReportArgs),

    /// Trace blast radius / dependencies using natural-language search
    Trace(TraceArgs),

    /// Manage filament configuration (see `docs/FILA-TOML.md`)
    Config(ConfigArgs),

    /// List, download, and inspect embedding/reranker models
    Model(ModelArgs),
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum OutputFormat {
    Text,
    Json,
}

#[derive(Args, Debug)]
struct SearchArgs {
    /// Natural-language query (e.g. "where do we handle authentication?")
    query: String,

    /// Maximum total results (default: `search.max_results` from fila.toml, else 25)
    #[arg(short = 'm', long)]
    max_results: Option<usize>,

    /// Maximum matches shown per file (text format)
    #[arg(long, default_value = "1")]
    per_file: usize,

    /// Show full chunk content instead of snippets (text format)
    #[arg(short = 'c', long)]
    content: bool,

    /// Include timing breakdown
    #[arg(long)]
    scores: bool,

    /// Show file paths only, like grep -l (text format)
    #[arg(short = 'l', long)]
    locate: bool,

    /// Emit only result metadata: path, line range, kind, score (JSON format)
    #[arg(short = 'j', long)]
    json_metadata: bool,

    /// Bound the emitted JSON document to N bytes (truncate content first,
    /// then drop trailing results; JSON format only)
    #[arg(short = 'b', long, value_name = "N")]
    max_bytes: Option<usize>,

    /// Use vector-only search (disable hybrid FTS; default: `search.vector_only`)
    #[arg(short = 'o', long)]
    vector_only: bool,

    /// RRF k parameter for score fusion (default: `search.rrf_k` from fila.toml, else 20)
    #[arg(long)]
    rrf_k: Option<f32>,

    /// Enable neural reranking (default: `search.rerank` from fila.toml)
    #[arg(short = 'r', long)]
    rerank: bool,

    /// Number of top results to rerank (default: `search.rerank_top` from fila.toml, else 50)
    #[arg(short = 't', long)]
    rerank_top: Option<usize>,

    /// Filter results to files under this path (e.g. "src/")
    #[arg(long)]
    filter_path: Option<String>,

    /// Narrow results to files named by a candidate document: `ARCHITECTURE.json`
    /// from `fila report -o DIR -f json`, a bare `{"paths": [...]}`, or `-` for stdin
    #[arg(short = 'n', long, value_name = "FILE|-")]
    narrow: Option<String>,

    /// Expand each hit with graph neighbors (callers, callees, siblings) via grahm
    #[arg(short = 'x', long)]
    expand: bool,

    /// Embedding model override (must match the index's model; default:
    /// `index.model` from fila.toml, else the index's own model)
    #[arg(short = 'e', long)]
    embedder: Option<String>,

    /// Repository to search (defaults to the current directory)
    #[arg(short = 'p', long)]
    path: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    format: OutputFormat,

    /// Force re-index of changed files before searching
    #[arg(short = 'u', long)]
    update: bool,

    #[command(flatten)]
    logging: LoggingArgs,
}

#[derive(Args, Debug)]
#[command(arg_required_else_help = true)]
struct IndexArgs {
    #[command(subcommand)]
    action: IndexAction,

    #[command(flatten)]
    logging: LoggingArgs,
}

#[derive(Subcommand, Debug)]
enum IndexAction {
    /// Index a repository: incremental by default; with an existing index,
    /// --force confirms a wipe and full re-index
    Init(IndexInitArgs),

    /// Print index statistics for a repository
    Show(IndexShowArgs),
}

#[derive(Args, Debug)]
struct IndexInitArgs {
    /// Repository to index (defaults to the current directory)
    path: Option<PathBuf>,

    /// Wipe an existing index (after confirmation) and re-index from scratch
    #[arg(long)]
    force: bool,

    /// Report what would be indexed without writing anything
    #[arg(long)]
    dry_run: bool,

    /// Index into the shared global store instead of <repo>/.fila.db
    #[arg(short = 'g', long)]
    global: bool,

    // --- common flags ---
    /// Embedding model to use
    #[arg(short = 'e', long)]
    embedder: Option<String>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    format: OutputFormat,
}

#[derive(Args, Debug)]
struct IndexShowArgs {
    /// Repository to show statistics for (defaults to the current directory)
    path: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    format: OutputFormat,
}

impl IndexArgs {
    /// The `--format` of whichever subcommand was given.
    fn format(&self) -> OutputFormat {
        match &self.action {
            IndexAction::Init(a) => a.format,
            IndexAction::Show(a) => a.format,
        }
    }
}

#[derive(Args, Debug)]
struct ReportArgs {
    /// Directory to write full grahm report artifacts into (creates it if missing)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Additional directories/files/glob patterns to ignore
    #[arg(short = 'i', long)]
    ignore: Vec<String>,

    /// Skip BLAKE3 file fingerprinting
    #[arg(long)]
    no_hash: bool,

    /// Follow symlinks during the scan (off by default for security)
    #[arg(long)]
    follow_symlinks: bool,

    /// Skip the dgrep index statistics section
    #[arg(long)]
    no_index: bool,

    // --- common flags ---
    /// Repository to report on (defaults to the current directory)
    repository: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    format: OutputFormat,

    #[command(flatten)]
    logging: LoggingArgs,
}

#[derive(Args, Debug)]
struct TraceArgs {
    /// Natural-language query whose hits seed the traversal (required unless `--attached`)
    query: Option<String>,

    /// Search results used as seeds (default: `search.max_results` from fila.toml, else 10)
    #[arg(short = 'm', long)]
    max_results: Option<usize>,

    /// Maximum traversal depth (unbounded by default)
    #[arg(short = 'd', long)]
    depth: Option<usize>,

    /// Also seed from detected entry points
    #[arg(short = 's', long)]
    seed_entry: bool,

    /// Take seeds from a `fila search -f json` document on stdin instead of running a search
    #[arg(short = 'a', long, conflicts_with = "query")]
    attached: bool,

    // --- common flags ---
    /// Repository to search and analyze (defaults to the current directory)
    #[arg(short = 'p', long)]
    path: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    format: OutputFormat,

    #[command(flatten)]
    logging: LoggingArgs,
}

#[derive(Args, Debug)]
struct ConfigArgs {
    #[command(subcommand)]
    action: ConfigAction,

    #[command(flatten)]
    logging: LoggingArgs,
}

#[derive(Subcommand, Debug)]
enum ConfigAction {
    /// Write or complete a `fila.toml` in the repository
    Init(ConfigInitArgs),

    /// Print the effective configuration with per-key sources
    Show(ConfigShowArgs),
}

#[derive(Args, Debug)]
struct ConfigInitArgs {
    /// Repository to initialize (defaults to the current directory)
    path: Option<PathBuf>,

    /// Fully regenerate an existing `fila.toml` from defaults (without this,
    /// init only completes missing keys and keeps existing values)
    #[arg(long)]
    force: bool,
}

#[derive(Args, Debug)]
struct ConfigShowArgs {
    /// Repository to show configuration for (defaults to the current directory)
    #[arg(long)]
    path: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    format: OutputFormat,

    #[command(flatten)]
    logging: LoggingArgs,
}

#[derive(Args, Debug)]
struct ModelArgs {
    #[command(subcommand)]
    action: ModelAction,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text", global = true)]
    format: OutputFormat,

    #[command(flatten)]
    logging: LoggingArgs,
}

#[derive(Subcommand, Debug)]
#[command(arg_required_else_help = true)]
enum ModelAction {
    /// Download the default embedding model into the filament cache
    Init {
        /// Replace the cached default model with a fresh download
        #[arg(long)]
        force: bool,
    },

    /// Table of every model with its cache status
    Show,

    /// Download a model into the filament cache (default: the default embedding model)
    Download {
        /// Model short name (see `fila model show`); defaults to the default model
        name: Option<String>,
    },

    /// Print the model cache directory (for scripts and CI)
    Path,
}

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

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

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
        Command::Trace(a) => a.format,
        Command::Config(a) => a.format(),
        Command::Model(a) => a.format,
    };
    let logging = match &cli.command {
        Command::Search(a) => &a.logging,
        Command::Index(a) => &a.logging,
        Command::Report(a) => &a.logging,
        Command::Trace(a) => &a.logging,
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
        Command::Trace(args) => run_trace(&args, &paths).await,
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
        candidates,
        ..SearchRequest::new("")
    };
    req.max_results = args.max_results.unwrap_or(effective.max_results);
    req.rrf_k = args.rrf_k.unwrap_or(effective.rrf_k);
    req.rerank_top = args.rerank_top.unwrap_or(effective.rerank_top);
    req.rerank = args.rerank || effective.rerank;
    req.vector_only = args.vector_only || effective.vector_only;
    req.model = resolution::resolve_search_model(args.embedder.as_deref(), &cfg.index)?;
    req.max_file_size = resolution::max_file_size_bytes(cfg.index.max_file_size_mb);

    let products = dgrep::search(&req, paths, args.scores).await?;
    if args.expand {
        let joined = unify::JoinedIndex::load(&repo).await?;
        let expanded = joined.expand_all(&products.results);
        match args.format {
            OutputFormat::Json => render::expanded_search_json(&products.query, &expanded),
            OutputFormat::Text => render::expanded_search_text(&expanded, args.scores),
        }
    } else {
        match args.format {
            OutputFormat::Json => {
                let mut doc = render::search_json_value(&products);
                if args.json_metadata {
                    fila_cli::budget::keep_metadata_only(&mut doc);
                }
                if let Some(max) = args.max_bytes {
                    fila_cli::budget::apply(&mut doc, max);
                }
                render::write_json(&doc)
            }
            OutputFormat::Text => {
                render::search_text(&products, args.content, args.locate, args.scores)
            }
        }
    }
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
/// registry mapping. The prompt only appears on a TTY; non-interactive runs
/// (piped stdin or non-TTY stdout) hard-error instead of blocking or polluting
/// a machine-readable stdout.
fn wipe_existing_index(repo: &Path, global: bool, paths: &Paths) -> Result<()> {
    use std::io::{self, IsTerminal, Write};
    let db_path = target_db_path(repo, global, paths)?;
    if !db_path.exists() {
        return Ok(());
    }
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        print!(
            "Wipe the index at '{}' and re-index from scratch? (y/N): ",
            db_path.display()
        ); // quiet-exception: interactive prompt
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        if !input.trim().eq_ignore_ascii_case("y") {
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

async fn run_trace(args: &TraceArgs, paths: &Paths) -> Result<()> {
    let repo = args
        .path
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    set_offline_flag();
    // Trace seeds via search; `[search]`/`[index].model` flow through the same
    // resolution as `fila search` (tuning keys beyond `max_results` land with
    // trace flag consolidation).
    let cfg = FilaConfig::load_for_indexing(&repo, args.config.as_deref())?;
    let products = if args.attached {
        let attached = fila_cli::attached::from_stdin()?;
        let query = attached.query.clone();
        let results = attached.to_results();
        unify::trace_from_results(&repo, &query, &results, args.depth, args.seed_entry).await?
    } else {
        let Some(query) = args.query.as_deref() else {
            anyhow::bail!("a query is required unless --attached is given");
        };
        let effective = resolution::resolve_search(&cfg);
        unify::trace(
            &repo,
            query,
            args.max_results.unwrap_or(effective.max_results),
            args.depth,
            args.seed_entry,
            resolution::resolve_search_model(None, &cfg.index)?,
            paths,
        )
        .await?
    };
    match args.format {
        OutputFormat::Json => render::trace_json(&products),
        OutputFormat::Text => render::trace_text(&products),
    }
}

impl ConfigArgs {
    /// The `--format` of whichever subcommand was given.
    fn format(&self) -> OutputFormat {
        match &self.action {
            ConfigAction::Show(a) => a.format,
            // `init` prints nothing machine-readable; its format is unused.
            ConfigAction::Init(_) => OutputFormat::Text,
        }
    }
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
                OutputFormat::Text => render::config_show_text(&cfg, config_file.as_deref(), &env),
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
        ModelAction::Show => {
            let entries = model::list(paths)?;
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
        ModelAction::Path => {
            println!("{}", model::effective_cache_dir(paths).display());
            Ok(())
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
        repository: args
            .repository
            .clone()
            .unwrap_or_else(|| PathBuf::from(".")),
        config: args.config.clone(),
        exclude: args.ignore.clone(),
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

    match args.format {
        OutputFormat::Json => {
            if let Some(dir) = &args.output {
                std::fs::create_dir_all(dir)?;
                grahm::dump(&products, grahm::ReportTarget::Directory(dir)).await?;
            }
            render::report_json(&grahm::summarize(&products), index.as_ref())
        }
        OutputFormat::Text => {
            if let Some(dir) = &args.output {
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
            Ok(())
        }
    }
}
