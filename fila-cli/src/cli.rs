//! The `fila` clap command tree: derive structs moved verbatim from main.rs so
//! `cli::command()` can render them for docs generation. Help is fully
//! clap-derived; the `///` doc comments are the single source for flag text.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser, Debug)]
#[command(name = "fila", version, about = "filament ultralight code analysis")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// The `clap::Command` tree behind `fila`; the entry point for external
/// renderers (docs-gen's facts extractor).
pub fn command() -> clap::Command {
    <Cli as clap::CommandFactory>::command()
}

/// Output/logging flags shared by every subcommand, listed last in each.
#[derive(Args, Debug)]
pub struct LoggingArgs {
    /// Verbose diagnostic logging on stderr
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Suppress non-essential output (always on if `--format json`)
    #[arg(short, long, global = true)]
    pub quiet: bool,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Search an indexed codebase using natural language. Vector → BM25 → RRF Fusion → (Optional) Reranking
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
pub enum OutputFormat {
    Text,
    Json,
}

#[derive(Args, Debug)]
pub struct SearchArgs {
    /// Natural-language query (e.g. "where do we handle authentication?")
    pub query: String,

    /// Maximum total results (default: `search.max_results` from fila.toml, else 25)
    #[arg(short = 'm', long)]
    pub max_results: Option<usize>,

    /// Maximum matches shown per file (text format)
    #[arg(long, default_value = "1")]
    pub per_file: usize,

    /// Show full chunk content instead of snippets (text format)
    #[arg(short = 'c', long)]
    pub content: bool,

    /// Include timing breakdown
    #[arg(long)]
    pub scores: bool,

    /// Show file paths only, like grep -l (text format)
    #[arg(short = 'l', long)]
    pub locate: bool,

    /// Emit only result metadata: path, line range, kind, score (JSON format)
    #[arg(short = 'j', long)]
    pub json_metadata: bool,

    /// Bound the emitted JSON document to N bytes (truncate content first,
    /// then drop trailing results; JSON format only)
    #[arg(short = 'b', long, value_name = "N")]
    pub max_bytes: Option<usize>,

    /// Use vector-only search (disable hybrid FTS; default: `search.vector_only`)
    #[arg(short = 'o', long)]
    pub vector_only: bool,

    /// RRF k parameter for score fusion (default: `search.rrf_k` from fila.toml, else 20)
    #[arg(long)]
    pub rrf_k: Option<f32>,

    /// Enable neural reranking (default: `search.rerank` from fila.toml)
    #[arg(short = 'r', long)]
    pub rerank: bool,

    /// Number of top results to rerank (default: `search.rerank_top` from fila.toml, else 50)
    #[arg(short = 't', long)]
    pub rerank_top: Option<usize>,

    /// Filter results to files under this path (e.g. "src/")
    #[arg(long)]
    pub filter_path: Option<String>,

    /// Narrow results to files named by a candidate document: `ARCHITECTURE.json`
    /// from `fila report -o DIR -f json`, a bare `{"paths": [...]}`, or `-` for stdin
    #[arg(short = 'n', long, value_name = "FILE|-")]
    pub narrow: Option<String>,

    /// Expand each hit with graph neighbors (callers, callees, siblings) via grahm
    #[arg(short = 'x', long)]
    pub expand: bool,

    /// Embedding model override (must match the index's model; default:
    /// `index.model` from fila.toml, else the index's own model)
    #[arg(short = 'e', long)]
    pub embedder: Option<String>,

    /// Repository to search (defaults to the current directory)
    #[arg(short = 'p', long)]
    pub path: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    pub format: OutputFormat,

    /// Force re-index of changed files before searching
    #[arg(short = 'u', long)]
    pub update: bool,

    #[command(flatten)]
    pub logging: LoggingArgs,
}

#[derive(Args, Debug)]
#[command(arg_required_else_help = true)]
pub struct IndexArgs {
    #[command(subcommand)]
    pub action: IndexAction,

    #[command(flatten)]
    pub logging: LoggingArgs,
}

#[derive(Subcommand, Debug)]
pub enum IndexAction {
    /// Index a repository: incremental by default; with an existing index,
    /// --force confirms a wipe and full re-index
    Init(IndexInitArgs),

    /// Print index statistics for a repository
    Show(IndexShowArgs),
}

#[derive(Args, Debug)]
pub struct IndexInitArgs {
    /// Repository to index (defaults to the current directory)
    pub path: Option<PathBuf>,

    /// Wipe an existing index (after confirmation) and re-index from scratch
    #[arg(long)]
    pub force: bool,

    /// Report what would be indexed without writing anything
    #[arg(long)]
    pub dry_run: bool,

    /// Index into the shared global store instead of <repo>/.fila.db
    #[arg(short = 'g', long)]
    pub global: bool,

    // --- common flags ---
    /// Embedding model to use
    #[arg(short = 'e', long)]
    pub embedder: Option<String>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    pub format: OutputFormat,
}

#[derive(Args, Debug)]
pub struct IndexShowArgs {
    /// Repository to show statistics for (defaults to the current directory)
    pub path: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    pub format: OutputFormat,
}

impl IndexArgs {
    /// The `--format` of whichever subcommand was given.
    pub fn format(&self) -> OutputFormat {
        match &self.action {
            IndexAction::Init(a) => a.format,
            IndexAction::Show(a) => a.format,
        }
    }
}

#[derive(Args, Debug)]
pub struct ReportArgs {
    /// Directory to write full grahm report artifacts into (creates it if missing)
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Additional directories/files/glob patterns to ignore
    #[arg(short = 'i', long)]
    pub ignore: Vec<String>,

    /// Skip BLAKE3 file fingerprinting
    #[arg(long)]
    pub no_hash: bool,

    /// Follow symlinks during the scan (off by default for security)
    #[arg(long)]
    pub follow_symlinks: bool,

    /// Skip the dgrep index statistics section
    #[arg(long)]
    pub no_index: bool,

    // --- common flags ---
    /// Repository to report on (defaults to the current directory)
    pub repository: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    pub format: OutputFormat,

    #[command(flatten)]
    pub logging: LoggingArgs,
}

#[derive(Args, Debug)]
pub struct TraceArgs {
    /// Natural-language query whose hits seed the traversal (required unless `--attached`)
    pub query: Option<String>,

    /// Search results used as seeds (default: `search.max_results` from fila.toml, else 10)
    #[arg(short = 'm', long)]
    pub max_results: Option<usize>,

    /// Maximum traversal depth (unbounded by default)
    #[arg(short = 'd', long)]
    pub depth: Option<usize>,

    /// Also seed from detected entry points
    #[arg(short = 's', long)]
    pub seed_entry: bool,

    #[arg(
        long,
        value_name = "KINDS",
        long_help = concat!(
            "Comma-separated edge kinds to traverse (default: all but `contains`)\n",
            "\nValid kinds:\n",
            "imports — file imports file\n",
            "calls — function calls function\n",
            "routes_to — API route dispatches to handler\n",
            "inherits_from — class extends/implements base\n",
            "depends_on — general architectural dependency",
        )
    )]
    pub via: Option<String>,

    /// Take seeds from a `fila search -f json` document on stdin instead of running a search
    #[arg(short = 'a', long, conflicts_with = "query")]
    pub attached: bool,

    /// Open an interactive ratatui accordion over the trace results (TTY only;
    /// conflicts with `--format json`)
    #[arg(short = 'i', long)]
    pub interactive: bool,

    // --- common flags ---
    /// Repository to search and analyze (defaults to the current directory)
    #[arg(short = 'p', long)]
    pub path: Option<PathBuf>,

    /// Path to a specific fila.toml configuration
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    pub format: OutputFormat,

    #[command(flatten)]
    pub logging: LoggingArgs,
}

#[derive(Args, Debug)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub action: ConfigAction,

    #[command(flatten)]
    pub logging: LoggingArgs,
}

#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// Write or complete a `fila.toml` in the repository
    Init(ConfigInitArgs),

    /// Print the effective configuration with per-key sources
    Show(ConfigShowArgs),
}

#[derive(Args, Debug)]
pub struct ConfigInitArgs {
    /// Repository to initialize (defaults to the current directory)
    pub path: Option<PathBuf>,

    /// Fully regenerate an existing `fila.toml` from defaults (without this,
    /// init only completes missing keys and keeps existing values)
    #[arg(long)]
    pub force: bool,
}

#[derive(Args, Debug)]
pub struct ConfigShowArgs {
    /// Repository to show configuration for (defaults to the current directory)
    #[arg(long)]
    pub path: Option<PathBuf>,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text")]
    pub format: OutputFormat,

    #[command(flatten)]
    pub logging: LoggingArgs,
}

#[derive(Args, Debug)]
pub struct ModelArgs {
    #[command(subcommand)]
    pub action: ModelAction,

    /// Output document format
    #[arg(short, long, value_enum, default_value = "text", global = true)]
    pub format: OutputFormat,

    #[command(flatten)]
    pub logging: LoggingArgs,
}

#[derive(Subcommand, Debug)]
#[command(arg_required_else_help = true)]
pub enum ModelAction {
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

impl ConfigArgs {
    /// The `--format` of whichever subcommand was given.
    pub fn format(&self) -> OutputFormat {
        match &self.action {
            ConfigAction::Show(a) => a.format,
            // `init` prints nothing machine-readable; its format is unused.
            ConfigAction::Init(_) => OutputFormat::Text,
        }
    }
}
