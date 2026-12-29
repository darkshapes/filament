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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const FULL_CONFIG: &str = r#"
schema_version = "3.0"

[scanner]
follow_symlinks = true
max_file_size_mb = 250
calculate_hashes = false

[scanner.exclusions]
directories = [".git", "vendor"]
files = [".DS_Store"]
extensions = ["tmp"]

[index]
model = "all-MiniLM-L6-v2"
enrich = true
max_file_size_mb = 5
batching_size = 128
adaptive_batch_min = 32
adaptive_batch_factor = 4

[search]
max_results = 100
rerank = true
rerank_top = 25
rrf_k = 60.0
vector_only = true
"#;

    #[test]
    fn parse_full_config() {
        let cfg: FilaConfig = toml::from_str(FULL_CONFIG).unwrap();
        assert_eq!(cfg.schema_version, "3.0");
        assert!(cfg.scanner.follow_symlinks);
        assert_eq!(cfg.scanner.max_file_size_mb, 250);
        assert!(!cfg.scanner.calculate_hashes);
        assert_eq!(cfg.index.model.as_deref(), Some("all-MiniLM-L6-v2"));
        assert!(cfg.index.enrich);
        assert_eq!(cfg.index.max_file_size_mb, 5);
        assert_eq!(cfg.index.batching_size, Some(128));
        assert_eq!(cfg.index.adaptive_batch_min, 32);
        assert_eq!(cfg.index.adaptive_batch_factor, 4);
        assert_eq!(cfg.search.max_results, 100);
        assert!(cfg.search.rerank);
        assert_eq!(cfg.search.rerank_top, 25);
        assert_eq!(cfg.search.rrf_k, 60.0);
        assert!(cfg.search.vector_only);
    }

    #[test]
    fn parse_minimal_scanner_only_config() {
        let cfg: FilaConfig =
            toml::from_str("[scanner]\nmax_file_size_mb = 50\n").expect("minimal file must parse");
        assert_eq!(cfg.schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(cfg.scanner.max_file_size_mb, 50);
        assert_eq!(cfg.index, IndexConfig::default());
        assert_eq!(cfg.search, SearchConfig::default());
    }

    #[test]
    fn parse_empty_file_is_valid() {
        let cfg: FilaConfig = toml::from_str("").unwrap();
        assert_eq!(cfg, FilaConfig::default());
    }

    #[test]
    fn index_max_file_size_mb_defaults_and_parses() {
        assert_eq!(IndexConfig::default().max_file_size_mb, 2);
        assert_eq!(
            (IndexConfig::default().max_file_size_mb as usize) * 1024 * 1024,
            dgrep::chunker::DEFAULT_MAX_FILE_SIZE,
            "config default must match the dgrep constant"
        );

        let cfg: FilaConfig = toml::from_str("[index]\nmax_file_size_mb = 8\n").unwrap();
        assert_eq!(cfg.index.max_file_size_mb, 8);

        let cfg: FilaConfig = toml::from_str("[index]\nenrich = true\n").unwrap();
        assert_eq!(
            cfg.index.max_file_size_mb,
            default_max_file_size_mb(),
            "absent key must fall back to the dgrep default"
        );
    }

    #[test]
    fn index_batch_knobs_default_and_validate() {
        let cfg: FilaConfig = toml::from_str("[index]\n").unwrap();
        assert_eq!(cfg.index.batching_size, None);
        assert_eq!(cfg.index.adaptive_batch_min, 64);
        assert_eq!(cfg.index.adaptive_batch_factor, 2);

        let mut cfg = FilaConfig::default();
        cfg.index.batching_size = Some(0);
        assert!(
            cfg.validate().is_err(),
            "batching_size = 0 must be rejected"
        );
        cfg.index.batching_size = None;
        cfg.index.adaptive_batch_min = 0;
        assert!(
            cfg.validate().is_err(),
            "adaptive_batch_min = 0 must be rejected"
        );
        cfg.index.adaptive_batch_min = 1;
        cfg.index.adaptive_batch_factor = 0;
        assert!(
            cfg.validate().is_err(),
            "adaptive_batch_factor = 0 must be rejected"
        );
    }

    #[test]
    fn reject_unknown_top_level_key() {
        let err = toml::from_str::<FilaConfig>("bogus = 1\n").unwrap_err();
        assert!(
            err.to_string().contains("bogus"),
            "error should name the offending key: {err}"
        );
    }

    #[test]
    fn reject_unknown_nested_key() {
        let err = toml::from_str::<FilaConfig>("[index]\nmodle = \"x\"\n").unwrap_err();
        assert!(
            err.to_string().contains("modle"),
            "error should name the offending key: {err}"
        );
    }

    #[test]
    fn to_grahm_carries_scanner_only() {
        let cfg: FilaConfig = toml::from_str(FULL_CONFIG).unwrap();
        let grahm_cfg = cfg.to_grahm();
        assert_eq!(grahm_cfg.schema_version, "3.0");
        assert_eq!(grahm_cfg.scanner, cfg.scanner);
    }

    #[test]
    fn init_default_creates_file_and_guards() {
        let dir = tempdir().unwrap();
        let (created, outcome) = init_default(dir.path(), false).expect("init should succeed");
        assert_eq!(outcome, InitOutcome::Created);
        assert_eq!(created, dir.path().join("fila.toml"));
        assert!(created.is_file());

        // Second init without force is an idempotent no-op merge.
        let (_, outcome) = init_default(dir.path(), false).expect("merge should succeed");
        assert_eq!(outcome, InitOutcome::Merged);
        // Second init with force regenerates.
        let (_, outcome) = init_default(dir.path(), true).expect("force should succeed");
        assert_eq!(outcome, InitOutcome::Regenerated);
    }

    #[test]
    fn init_default_explicit_toml_target() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("custom.toml");
        let (created, _) = init_default(&target, false).expect("init should succeed");
        assert_eq!(created, target);
        assert!(target.is_file());
    }

    #[test]
    fn init_default_writes_parsable_config() {
        let dir = tempdir().unwrap();
        let (created, _) = init_default(dir.path(), false).unwrap();
        let cfg = FilaConfig::load_from_path(&created).expect("generated file must load");
        assert_eq!(cfg, FilaConfig::default());
    }

    #[test]
    fn init_merge_fills_missing_sections() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "[index]\nenrich = true\n").unwrap();

        let (_, outcome) = init_default(dir.path(), false).unwrap();
        assert_eq!(outcome, InitOutcome::Merged);

        let cfg = FilaConfig::load_from_path(&path).unwrap();
        assert!(cfg.index.enrich, "existing value must survive");
        assert_eq!(
            cfg.search,
            SearchConfig::default(),
            "missing section filled"
        );
        assert_eq!(
            cfg.scanner,
            ScannerConfig::default(),
            "missing section filled"
        );
    }

    #[test]
    fn init_merge_preserves_comments_and_ordering() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(
            &path,
            "# my project config\nschema_version = \"3.0\"\n\n[search]\nmax_results = 99 # tuned\n",
        )
        .unwrap();

        init_default(dir.path(), false).unwrap();
        let merged = fs::read_to_string(&path).unwrap();
        assert!(merged.contains("# my project config"));
        assert!(merged.contains("# tuned"));
        assert!(merged.contains("max_results = 99"));
        // The first line stays the user's, not a generated header.
        assert!(merged.starts_with("# my project config"));

        let cfg = FilaConfig::load_from_path(&path).unwrap();
        assert_eq!(cfg.search.max_results, 99);
        assert!(!cfg.search.rerank, "sibling keys filled");
    }

    #[test]
    fn init_merge_fills_missing_keys_within_existing_sections() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "[index]\nenrich = true\n").unwrap();

        init_default(dir.path(), false).unwrap();
        let cfg = FilaConfig::load_from_path(&path).unwrap();
        assert!(cfg.index.enrich);
        assert_eq!(
            cfg.index.model, None,
            "missing key filled with default (null)"
        );
    }

    #[test]
    fn init_merge_is_idempotent() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "[index]\nenrich = true\n").unwrap();

        init_default(dir.path(), false).unwrap();
        let once = fs::read_to_string(&path).unwrap();
        let (_, outcome) = init_default(dir.path(), false).unwrap();
        assert_eq!(outcome, InitOutcome::Merged);
        let twice = fs::read_to_string(&path).unwrap();
        assert_eq!(once, twice, "a complete file must not change on re-merge");
    }

    #[test]
    fn init_merge_rejects_broken_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "[index]\nmodle = \"x\"\n").unwrap();

        let err = init_default(dir.path(), false).unwrap_err();
        assert!(
            format!("{err:#}").contains("modle"),
            "error should name the offending key: {err:#}"
        );
        // The broken file is untouched.
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[index]\nmodle = \"x\"\n"
        );
    }

    #[test]
    fn init_force_regenerates_over_existing_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "[index]\nenrich = true\n").unwrap();

        let (_, outcome) = init_default(dir.path(), true).unwrap();
        assert_eq!(outcome, InitOutcome::Regenerated);
        let cfg = FilaConfig::load_from_path(&path).unwrap();
        assert_eq!(cfg, FilaConfig::default(), "force overwrites user values");
    }

    #[test]
    fn load_missing_path_errors() {
        let dir = tempdir().unwrap();
        assert!(FilaConfig::load_from_path(dir.path().join("nope.toml")).is_err());
    }

    #[test]
    fn find_or_default_discovers_repo_config() {
        let dir = tempdir().unwrap();
        let (cfg, found) = FilaConfig::find_or_default(dir.path());
        assert_eq!(cfg, FilaConfig::default());
        assert!(found.is_none());

        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "[index]\nenrich = true\n").unwrap();
        let (cfg, found) = FilaConfig::find_or_default(dir.path());
        assert_eq!(found.as_deref(), Some(path.as_path()));
        assert!(cfg.index.enrich);
    }

    #[test]
    fn find_or_error_no_config_is_defaults() {
        let dir = tempdir().unwrap();
        let (cfg, found) = FilaConfig::find_or_error(dir.path()).unwrap();
        assert_eq!(cfg, FilaConfig::default());
        assert!(found.is_none());
    }

    #[test]
    fn load_for_indexing_no_config_is_defaults() {
        let dir = tempdir().unwrap();
        let cfg = FilaConfig::load_for_indexing(dir.path(), None).expect("no file, no error");
        assert_eq!(cfg, FilaConfig::default());
    }

    #[test]
    fn load_for_indexing_reads_discovered_config() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(CONFIG_FILENAME), "[index]\nenrich = true\n").unwrap();
        let cfg = FilaConfig::load_for_indexing(dir.path(), None).expect("valid file");
        assert!(cfg.index.enrich);
    }

    #[test]
    fn load_for_indexing_broken_config_is_hard_error() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(CONFIG_FILENAME), "[index]\nmodle = \"x\"\n").unwrap();
        let err = FilaConfig::load_for_indexing(dir.path(), None)
            .expect_err("a broken config must not be silently ignored");
        assert!(
            format!("{err:#}").contains("modle"),
            "error should name the offending key: {err:#}"
        );
    }

    #[test]
    fn load_for_indexing_explicit_path_wins() {
        let dir = tempdir().unwrap();
        // A broken discovered fila.toml is irrelevant when --config names another file.
        fs::write(dir.path().join(CONFIG_FILENAME), "[index]\nmodle = \"x\"\n").unwrap();
        let explicit = dir.path().join("other.toml");
        fs::write(&explicit, "[search]\nmax_results = 7\n").unwrap();
        let cfg = FilaConfig::load_for_indexing(dir.path(), Some(&explicit))
            .expect("explicit path must load");
        assert_eq!(cfg.search.max_results, 7);
    }

    #[test]
    fn find_or_error_broken_config_is_hard_error() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join(CONFIG_FILENAME), "[index]\nmodle = \"x\"\n").unwrap();
        let err = FilaConfig::find_or_error(dir.path()).unwrap_err();
        assert!(
            format!("{err:#}").contains("modle"),
            "error should name the offending key: {err:#}"
        );
    }

    #[test]
    fn find_or_error_accepts_scanner_only_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "max_file_size_mb = 42\n").unwrap();
        let (cfg, found) = FilaConfig::find_or_error(dir.path()).unwrap();
        assert_eq!(found.as_deref(), Some(path.as_path()));
        assert_eq!(cfg.scanner.max_file_size_mb, 42);
        assert_eq!(cfg.index, IndexConfig::default());
        assert_eq!(cfg.search, SearchConfig::default());
    }

    #[test]
    fn find_or_error_accepts_older_schema_version() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILENAME);
        fs::write(&path, "schema_version = \"2.0\"\n").unwrap();
        let (cfg, found) = FilaConfig::find_or_error(dir.path()).unwrap();
        assert_eq!(found.as_deref(), Some(path.as_path()));
        assert_eq!(cfg.schema_version, "2.0");
        assert_eq!(cfg.scanner, ScannerConfig::default());
    }

    #[test]
    fn save_roundtrip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("out.toml");
        let cfg = FilaConfig {
            search: SearchConfig {
                rrf_k: 42.0,
                ..SearchConfig::default()
            },
            ..FilaConfig::default()
        };
        cfg.save_to_path(&path).unwrap();
        let loaded = FilaConfig::load_from_path(&path).unwrap();
        assert_eq!(loaded, cfg);
    }

    #[test]
    fn backup_and_save_copies_existing_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("out.toml");

        // No prior file: no backup.
        let backup = FilaConfig::default().backup_and_save(&path).unwrap();
        assert!(backup.is_none());
        assert!(path.is_file());

        // Existing file: .bak created with the previous contents.
        fs::write(&path, "# old\n").unwrap();
        let backup = FilaConfig::default().backup_and_save(&path).unwrap();
        let backup = backup.expect("backup should exist");
        assert_eq!(backup, dir.path().join("out.toml.bak"));
        assert_eq!(fs::read_to_string(&backup).unwrap(), "# old\n");
    }

    #[test]
    fn invalid_max_file_size_rejected() {
        let dir = tempdir().unwrap();
        let mut cfg = FilaConfig::default();
        cfg.scanner.max_file_size_mb = 0;
        assert!(cfg.validate().is_err());
        assert!(cfg.save_to_path(dir.path().join("out.toml")).is_err());
        assert!(!dir.path().join("out.toml").exists());
    }
}
