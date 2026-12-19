//! The project-wide `fila.toml` schema: loading, validation, and serialization.
//!
//! The scanner section type (`ScannerConfig` and friends) stays in
//! `brahm::config` — brahm's pipeline consumes it directly, and fila-cli
//! depends on brahm (not vice versa), so a crate-level move is not possible.
//!
//! `fila.toml` is owned by filament as a whole, not by any one backend: the
//! `[scanner]` section configures brahm's repository scan, while `[index]` and
//! `[search]` pin the dgrep settings that must not drift between invocations
//! (a model or `enrich` change silently corrupts the index).
//!
//! Precedence is resolved at the fila-cli boundary: CLI flag > `fila.toml` >
//! built-in default. Every section is `#[serde(default)]`, so a minimal file
//! may contain any subset; unknown keys are rejected so typos fail loudly.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub use brahm::config::{BrahmConfig, ExclusionConfig, ScannerConfig};

/// Config filename, shared by [`FilaConfig::init_default`] and discovery.
pub const CONFIG_FILENAME: &str = "fila.toml";

/// Current `fila.toml` schema version written by [`FilaConfig::default`].
pub const CONFIG_SCHEMA_VERSION: &str = "3.0";

/// Project-wide `fila.toml`: scanner (brahm), indexing, and search settings.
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
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct IndexConfig {
    /// Embedding model name; `None` uses the built-in default model.
    #[serde(default)]
    pub model: Option<String>,
    /// Feed brahm symbol context into chunks before embedding (changes
    /// embeddings; toggling requires a re-index).
    #[serde(default)]
    pub enrich: bool,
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

/// Generates a default `fila.toml` configuration at `target`.
///
/// `target` may be a directory (config is written as `fila.toml` inside it,
/// creating the directory if needed) or a path to a `.toml` file. Fails if the
/// file already exists unless `force` is set. Returns the written file path.
pub fn init_default(target: &Path, force: bool) -> Result<PathBuf> {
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
        bail!(
            "configuration file '{}' already exists; pass --force to overwrite",
            target_file.display()
        );
    }

    FilaConfig::default().save_to_path(&target_file)?;
    Ok(target_file)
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
        Ok(config)
    }

    /// Locates `fila.toml` in `repo_path`, falling back to the current
    /// directory's `fila.toml`; `(Self::default(), None)` when neither exists.
    pub fn find_or_default<P: AsRef<Path>>(repo_path: P) -> (Self, Option<PathBuf>) {
        let candidates = [
            repo_path.as_ref().join(CONFIG_FILENAME),
            PathBuf::from(CONFIG_FILENAME),
        ];
        for path in candidates {
            if path.is_file() {
                if let Ok(cfg) = Self::load_from_path(&path) {
                    return (cfg, Some(path));
                }
            }
        }
        (Self::default(), None)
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

    /// The brahm-shaped view of this config (scanner section only).
    pub fn to_brahm(&self) -> BrahmConfig {
        BrahmConfig {
            schema_version: self.schema_version.clone(),
            scanner: self.scanner.clone(),
        }
    }

    /// Validates configuration values.
    pub fn validate(&self) -> Result<()> {
        self.scanner.validate()?;
        Ok(())
    }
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
    fn to_brahm_carries_scanner_only() {
        let cfg: FilaConfig = toml::from_str(FULL_CONFIG).unwrap();
        let brahm_cfg = cfg.to_brahm();
        assert_eq!(brahm_cfg.schema_version, "3.0");
        assert_eq!(brahm_cfg.scanner, cfg.scanner);
    }

    #[test]
    fn init_default_creates_file_and_guards() {
        let dir = tempdir().unwrap();
        let created = init_default(dir.path(), false).expect("init should succeed");
        assert_eq!(created, dir.path().join("fila.toml"));
        assert!(created.is_file());

        // Second init without force must fail safely.
        assert!(init_default(dir.path(), false).is_err());
        // Second init with force must succeed.
        assert!(init_default(dir.path(), true).is_ok());
    }

    #[test]
    fn init_default_explicit_toml_target() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("custom.toml");
        let created = init_default(&target, false).expect("init should succeed");
        assert_eq!(created, target);
        assert!(target.is_file());
    }

    #[test]
    fn init_default_writes_parsable_config() {
        let dir = tempdir().unwrap();
        let created = init_default(dir.path(), false).unwrap();
        let cfg = FilaConfig::load_from_path(&created).expect("generated file must load");
        assert_eq!(cfg, FilaConfig::default());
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
