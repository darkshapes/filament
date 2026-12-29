// SPDX-License-Identifier: blessing
//! The project-wide `fila.toml` schema: loading, validation, and serialization.
//!
//! The scanner section type (`ScannerConfig` and friends) stays in
//! `grahm::config` — grahm's pipeline consumes it directly, and fila-cli
//! depends on grahm (not vice versa), so a crate-level move is not possible.
//!
//! `fila.toml` is owned by filament as a whole, not by any one backend: the
//! `[scanner]` section configures grahm's repository scan, while `[index]` and
//! `[search]` pin the dgrep settings that must not drift between invocations
//! (a model or `enrich` change silently corrupts the index).
//!
//! Precedence is resolved at the fila-cli boundary: CLI flag > `fila.toml` >
//! built-in default. Every section is `#[serde(default)]`, so a minimal file
//! may contain any subset; unknown keys are rejected so typos fail loudly.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use dgrep::paths::Paths;
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table};

pub use grahm::config::{ExclusionConfig, GrahmConfig, ScannerConfig};

/// The environment's influence on the effective configuration, for
/// `config show`. Precedence: environment > `fila.toml` > built-in default.
///
/// Cache directories are out of `fila.toml` scope by design (env-var-driven);
/// they are reported here so `config show` reflects the whole effective
/// configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvSources {
    /// Whether any tracked env var is set and non-empty.
    pub active: bool,
    /// `(name, value)` of every set tracked var, in declaration order.
    pub vars: Vec<(String, String)>,
    /// Effective state root (`$FILAMENT_HOME` or `~/.config/fila`).
    pub state_root: PathBuf,
    /// Effective model cache (`$HF_HOME/hub`, else `$FILAMENT_MODEL_CACHE`,
    /// else `~/.cache/huggingface/hub`).
    pub model_cache: PathBuf,
}

/// Tracked environment variables, in the order `config show` lists them.
const ENV_VARS: &[&str] = &[
    "FILAMENT_HOME",
    "FILAMENT_MODEL_CACHE",
    "HF_HOME",
    "HF_HUB_OFFLINE",
    "DGREP_BATCH_SIZE",
    "FASTEMBED_CACHE_DIR",
    "RUST_LOG",
];

impl EnvSources {
    /// Snapshot the environment. `state_root` comes from the injected
    /// [`Paths`]; `model_cache` resolves through
    /// `crate::model::effective_cache_dir` so `$HF_HOME` wins over
    /// `$FILAMENT_MODEL_CACHE`, matching model resolution.
    pub fn from_environment(paths: &Paths) -> Self {
        let vars: Vec<(String, String)> = ENV_VARS
            .iter()
            .filter_map(|name| {
                std::env::var(name)
                    .ok()
                    .filter(|v| !v.is_empty())
                    .map(|v| ((*name).to_string(), v))
            })
            .collect();
        Self {
            active: !vars.is_empty(),
            vars,
            state_root: paths.state_root().to_path_buf(),
            model_cache: crate::model::effective_cache_dir(paths),
        }
    }
}

/// Config filename, shared by [`FilaConfig::init_default`] and discovery.
pub const CONFIG_FILENAME: &str = "fila.toml";

/// Current `fila.toml` schema version written by [`FilaConfig::default`].
/// Defined in `fila_hash::schema` (single source of truth).
pub use fila_hash::schema::CONFIG_SCHEMA_VERSION;

/// Project-wide `fila.toml`: scanner (grahm), indexing, and search settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FilaConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    #[serde(default)]
    pub scanner: ScannerConfig,
    #[serde(default)]
    pub index: IndexConfig,
    #[serde(default)]
    pub search: SearchConfig,
}

impl Default for FilaConfig {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            scanner: ScannerConfig::default(),
            index: IndexConfig::default(),
            search: SearchConfig::default(),
        }
    }
}

fn default_schema_version() -> String {
    CONFIG_SCHEMA_VERSION.to_string()
}

/// `[index]`: settings that change what gets embedded. Pinning them in the
/// repo prevents per-invocation drift between index runs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IndexConfig {
    /// Embedding model name; `None` uses the built-in default model.
    #[serde(default)]
    pub model: Option<String>,
    /// Feed grahm symbol context into chunks before embedding (changes
    /// embeddings; toggling requires a re-index).
    #[serde(default)]
    pub enrich: bool,
    /// Files larger than this many MB are skipped during index/sync instead
    /// of read and parsed.
    #[serde(default = "default_max_file_size_mb")]
    pub max_file_size_mb: u64,
    /// Fixed ONNX Runtime batch size; `None` uses the RAM-adaptive equation.
    /// Overridden per run by `DGREP_BATCH_SIZE`.
    #[serde(default)]
    pub batching_size: Option<usize>,
    /// Lower clamp of the adaptive batch-size equation.
    #[serde(default = "default_adaptive_batch_min")]
    pub adaptive_batch_min: usize,
    /// Multiplier on `adaptive_batch_min` per doubling of available memory.
    #[serde(default = "default_adaptive_batch_factor")]
    pub adaptive_batch_factor: usize,
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            model: None,
            enrich: false,
            max_file_size_mb: default_max_file_size_mb(),
            batching_size: None,
            adaptive_batch_min: default_adaptive_batch_min(),
            adaptive_batch_factor: default_adaptive_batch_factor(),
        }
    }
}

fn default_max_file_size_mb() -> u64 {
    // Matches dgrep::chunker::DEFAULT_MAX_FILE_SIZE (2 MB).
    (dgrep::chunker::DEFAULT_MAX_FILE_SIZE / (1024 * 1024)) as u64
}

fn default_adaptive_batch_min() -> usize {
    64
}

fn default_adaptive_batch_factor() -> usize {
    2
}

/// `[search]`: retrieval tuning, stable per project.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SearchConfig {
    /// Maximum total results per search.
    #[serde(default = "default_max_results")]
    pub max_results: usize,
    /// Enable neural reranking (slower, more accurate).
    #[serde(default)]
    pub rerank: bool,
    /// Number of top results to rerank.
    #[serde(default = "default_rerank_top")]
    pub rerank_top: usize,
    /// RRF k parameter for score fusion.
    #[serde(default = "default_rrf_k")]
    pub rrf_k: f32,
    /// Use vector-only search (disable hybrid FTS).
    #[serde(default)]
    pub vector_only: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            max_results: default_max_results(),
            rerank: false,
            rerank_top: default_rerank_top(),
            rrf_k: default_rrf_k(),
            vector_only: false,
        }
    }
}

fn default_max_results() -> usize {
    25
}

fn default_rerank_top() -> usize {
    50
}

fn default_rrf_k() -> f32 {
    20.0
}

/// Outcome of [`init_default`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitOutcome {
    /// A complete default `fila.toml` was written.
    Created,
    /// An existing file was completed with only the missing keys.
    Merged,
    /// An existing file was fully regenerated (`--force`).
    Regenerated,
}

/// Generates or completes a `fila.toml` configuration at `target`.
///
/// `target` may be a directory (config is written as `fila.toml` inside it,
/// creating the directory if needed) or a path to a `.toml` file.
///
/// - No file: writes a complete default `fila.toml`.
/// - File exists, no `force`: idempotent merge — missing sections and keys
///   are appended from the defaults; existing values, comments, and ordering
///   are preserved. A file that parses but fails validation is a hard error.
/// - File exists, `force`: the file is fully regenerated from defaults.
///
/// Returns the written file path and what happened to it.
pub fn init_default(target: &Path, force: bool) -> Result<(PathBuf, InitOutcome)> {
    let target_file: PathBuf = if target.is_dir() {
        target.join(CONFIG_FILENAME)
    } else if target.extension().is_some_and(|ext| ext == "toml") {
        target.to_path_buf()
    } else {
        if !target.exists() {
            fs::create_dir_all(target)?;
        }
        target.join(CONFIG_FILENAME)
    };

    if target_file.exists() && !force {
        merge_missing_keys(&target_file)?;
        return Ok((target_file, InitOutcome::Merged));
    }

    let outcome = if target_file.exists() {
        InitOutcome::Regenerated
    } else {
        InitOutcome::Created
    };
    FilaConfig::default().save_to_path(&target_file)?;
    Ok((target_file, outcome))
}

/// Appends every default section/key the file does not carry, via
/// `toml_edit` so comments, ordering, and existing values survive untouched.
fn merge_missing_keys(path: &Path) -> Result<()> {
    let content = fs::read_to_string(path)
        .with_context(|| format!("could not read config '{}'", path.display()))?;
    let mut doc: DocumentMut = content
        .parse()
        .with_context(|| format!("invalid config '{}'", path.display()))?;

    // Strict-parse first: a broken file must not be silently "completed".
    let existing: FilaConfig =
        toml::from_str(&content).with_context(|| format!("invalid config '{}'", path.display()))?;
    existing.validate()?;

    let defaults: DocumentMut = toml::to_string_pretty(&FilaConfig::default())
        .context("serializing default config")?
        .parse()
        .expect("default config must parse");
    merge_table(&mut doc, defaults.as_table());

    // The merged document must still parse and validate as a full fila.toml.
    let merged: FilaConfig = toml::from_str(&doc.to_string())
        .with_context(|| format!("merged config '{}'", path.display()))?;
    merged.validate()?;

    fs::write(path, doc.to_string())
        .with_context(|| format!("could not write config '{}'", path.display()))?;
    Ok(())
}

/// Recursively fills `target` with every entry `defaults` has that `target`
/// lacks; sub-tables merge key-by-key, arrays and scalars are never touched.
fn merge_table(target: &mut Table, defaults: &Table) {
    for (key, default_item) in defaults.iter() {
        match target.entry(key) {
            toml_edit::Entry::Occupied(mut occupied) => {
                if let (Item::Table(existing), Item::Table(default_sub)) =
                    (occupied.get_mut(), default_item)
                {
                    merge_table(existing, default_sub);
                }
            }
            toml_edit::Entry::Vacant(vacant) => {
                vacant.insert(default_item.clone());
            }
        }
    }
}

impl FilaConfig {
    /// Loads a configuration from a given file path.
    pub fn load_from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        let content = fs::read_to_string(path)
            .with_context(|| format!("could not read config '{}'", path.display()))?;
        let config: Self = toml::from_str(&content)
            .with_context(|| format!("invalid config '{}'", path.display()))?;
        config.validate()?;
        if config.schema_version != CONFIG_SCHEMA_VERSION {
            tracing::warn!(
                "'{}' has schema_version '{}'; current is '{}' — regenerate with `fila config init --force`",
                path.display(),
                config.schema_version,
                CONFIG_SCHEMA_VERSION
            );
        }
        Ok(config)
    }

    /// Locates `fila.toml` in `repo_path`, or returns `(Self::default(), None)`
    /// when it does not exist.
    ///
    /// Lenient by contract: a file that exists but fails to parse falls
    /// through to the defaults. Use [`FilaConfig::find_or_error`] for
    /// callers that must distinguish "no config" from "broken config".
    pub fn find_or_default<P: AsRef<Path>>(repo_path: P) -> (Self, Option<PathBuf>) {
        let path = repo_path.as_ref().join(CONFIG_FILENAME);
        if path.is_file() {
            if let Ok(cfg) = Self::load_from_path(&path) {
                return (cfg, Some(path));
            }
        }
        (Self::default(), None)
    }

    /// Like [`FilaConfig::find_or_default`], but a `fila.toml` that exists
    /// yet fails to parse the full schema falls back to a scanner-only
    /// parse (a legacy `GrahmConfig`-shaped file); only a file that fails
    /// both is a hard error. A file carrying `schema_version` never falls
    /// back: it claims to be a full `fila.toml` and must parse as one.
    pub fn find_or_error<P: AsRef<Path>>(repo_path: P) -> Result<(Self, Option<PathBuf>)> {
        let path = repo_path.as_ref().join(CONFIG_FILENAME);
        if path.is_file() {
            match Self::load_from_path(&path) {
                Ok(cfg) => return Ok((cfg, Some(path))),
                Err(err) => {
                    if !Self::file_carries_schema_version(&path) {
                        if let Ok(cfg) = Self::parse_scanner_only(path.as_ref()) {
                            tracing::warn!(
                                "'{}' is not a full fila.toml; using its scanner keys only: {err:#}",
                                path.display()
                            );
                            return Ok((cfg, Some(path)));
                        }
                    }
                    return Err(err);
                }
            }
        }
        Ok((Self::default(), None))
    }

    /// Whether a config file carries a non-commented `schema_version` key.
    fn file_carries_schema_version(path: &Path) -> bool {
        fs::read_to_string(path)
            .map(|content| {
                content.lines().any(|line| {
                    let line = line.trim_start();
                    !line.starts_with('#') && line.starts_with("schema_version")
                })
            })
            .unwrap_or(false)
    }

    /// Parses a legacy `GrahmConfig`-shaped `fila.toml` (scanner keys only,
    /// no `schema_version`/`[index]`/`[search]`) via grahm's scanner-only
    /// parser; unknown keys are rejected at every level.
    fn parse_scanner_only(path: &Path) -> Result<Self> {
        let grahm_cfg = GrahmConfig::load_scanner_only(path)
            .with_context(|| format!("invalid config '{}'", path.display()))?;
        Ok(Self {
            scanner: grahm_cfg.scanner,
            ..Self::default()
        })
    }

    /// Serializes and writes configuration to a given destination.
    pub fn save_to_path<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let path = path.as_ref();
        self.validate()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let toml_str = toml::to_string_pretty(self)?;
        fs::write(path, toml_str)?;
        Ok(())
    }

    /// Creates a `.bak` backup if `path` exists before saving updated configuration.
    pub fn backup_and_save<P: AsRef<Path>>(&self, path: P) -> Result<Option<PathBuf>> {
        let p = path.as_ref();
        let backup = if p.is_file() {
            let mut bak = p.to_path_buf();
            let filename = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(CONFIG_FILENAME);
            bak.set_file_name(format!("{filename}.bak"));
            fs::copy(p, &bak)?;
            Some(bak)
        } else {
            None
        };
        self.save_to_path(p)?;
        Ok(backup)
    }

    /// Strict loading for `index`/`search`: an explicit `--config` path must
    /// load, a discovered-but-broken `fila.toml` is a hard error (a silently
    /// ignored config could flip the embedding model or `enrich`), and a
    /// missing file yields defaults.
    pub fn load_for_indexing(repo: &Path, explicit: Option<&Path>) -> Result<Self> {
        if let Some(path) = explicit {
            return Self::load_from_path(path);
        }
        let path = repo.join(CONFIG_FILENAME);
        if path.is_file() {
            return Self::load_from_path(&path)
                .with_context(|| format!("could not load config '{}'", path.display()));
        }
        Ok(Self::default())
    }

    /// The grahm-shaped view of this config (scanner section only).
    pub fn to_grahm(&self) -> GrahmConfig {
        GrahmConfig {
            schema_version: self.schema_version.clone(),
            scanner: self.scanner.clone(),
        }
    }

    /// Validates configuration values.
    pub fn validate(&self) -> Result<()> {
        self.scanner.validate()?;
        validate_index(&self.index)?;
        Ok(())
    }
}

/// `[index]` batch knobs must be positive when present; zero would either be
/// meaningless (fixed size) or silently clamped (adaptive knobs).
fn validate_index(index: &IndexConfig) -> Result<()> {
    if let Some(0) = index.batching_size {
        anyhow::bail!("index.batching_size must be >= 1 when set");
    }
    if index.adaptive_batch_min == 0 {
        anyhow::bail!("index.adaptive_batch_min must be >= 1");
    }
    if index.adaptive_batch_factor == 0 {
        anyhow::bail!("index.adaptive_batch_factor must be >= 1");
    }
    Ok(())
}
