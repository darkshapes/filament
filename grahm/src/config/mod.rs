//! GRAHM scanner configuration — the `[scanner]` section of `fila.toml`.
//!
//! The project-wide `fila.toml` schema (`FilaConfig`, adding `[index]` and
//! `[search]` sections) lives in `fila-cli::config`; the types here are
//! grahm's own inputs, consumed directly by the scanner pipeline.

use crate::errors::{GrahmError, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

/// Generates a default `fila.toml` configuration at `target`.
///
/// `target` may be a directory (config is written as `fila.toml` inside it,
/// creating the directory if needed) or a path to a `.toml` file. Fails if the
/// file already exists unless `force` is set. Returns the written file path.
///
/// Kept as grahm's scanner-only scaffolding; the project-wide equivalent is
/// `fila_cli::config::init_default`, which writes all sections.
pub fn init_default(target: &Path, force: bool) -> Result<PathBuf> {
    let target_file: PathBuf = if target.is_dir() {
        target.join("fila.toml")
    } else if target.extension().is_some_and(|ext| ext == "toml") {
        target.to_path_buf()
    } else {
        if !target.exists() {
            fs::create_dir_all(target)?;
        }
        target.join("fila.toml")
    };

    if target_file.exists() && !force {
        warn!(
            "Configuration file already exists at '{}'. Pass force = true to overwrite.",
            target_file.display()
        );
        return Err(GrahmError::Config(format!(
            "Configuration file '{}' already exists. Aborting to prevent accidental data loss. Use force to overwrite.",
            target_file.display()
        )));
    }

    let default_config = GrahmConfig::default();
    default_config.save_to_path(&target_file)?;

    info!(
        "Successfully initialized GRAHM configuration at '{}'.",
        target_file.display()
    );
    Ok(target_file)
}

/// GRAHM scanner configuration: the `[scanner]` section of `fila.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GrahmConfig {
    #[serde(default = "default_config_schema_version")]
    pub schema_version: String,
    #[serde(default)]
    pub scanner: ScannerConfig,
}

impl Default for GrahmConfig {
    fn default() -> Self {
        Self {
            schema_version: default_config_schema_version(),
            scanner: ScannerConfig::default(),
        }
    }
}

fn default_config_schema_version() -> String {
    fila_hash::schema::CONFIG_SCHEMA_VERSION.to_string()
}

/// Scanner subsystem configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ScannerConfig {
    /// Whether to follow directory symlinks (default: false for security).
    #[serde(default = "default_follow_symlinks")]
    pub follow_symlinks: bool,

    /// Maximum file size in megabytes to process or hash (default: 100 MB).
    #[serde(default = "default_max_file_size_mb")]
    pub max_file_size_mb: u64,

    /// Whether to calculate BLAKE3 integrity fingerprints (default: true).
    #[serde(default = "default_calculate_hashes")]
    pub calculate_hashes: bool,

    /// Configured exclusion patterns.
    #[serde(default)]
    pub exclusions: ExclusionConfig,
}

fn default_follow_symlinks() -> bool {
    false
}

fn default_max_file_size_mb() -> u64 {
    100
}

fn default_calculate_hashes() -> bool {
    true
}

impl Default for ScannerConfig {
    fn default() -> Self {
        Self {
            follow_symlinks: default_follow_symlinks(),
            max_file_size_mb: default_max_file_size_mb(),
            calculate_hashes: default_calculate_hashes(),
            exclusions: ExclusionConfig::default(),
        }
    }
}

/// Exclusion rules for scanning.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExclusionConfig {
    /// Directory names or patterns to skip.
    #[serde(default = "default_excluded_directories")]
    pub directories: Vec<String>,

    /// Specific file names or patterns to skip.
    #[serde(default = "default_excluded_files")]
    pub files: Vec<String>,

    /// File extensions to skip.
    #[serde(default = "default_excluded_extensions")]
    pub extensions: Vec<String>,
}

fn default_excluded_directories() -> Vec<String> {
    vec![
        ".git".to_string(),
        "node_modules".to_string(),
        "target".to_string(),
        "fixtures".to_string(),
        "dist".to_string(),
        "build".to_string(),
        ".next".to_string(),
        "__pycache__".to_string(),
        ".venv".to_string(),
        "venv".to_string(),
        ".idea".to_string(),
        ".vscode".to_string(),
        ".turbo".to_string(),
        "coverage".to_string(),
    ]
}

fn default_excluded_files() -> Vec<String> {
    vec![".DS_Store".to_string(), "Thumbs.db".to_string()]
}

fn default_excluded_extensions() -> Vec<String> {
    vec!["tmp".to_string(), "swp".to_string(), "bak".to_string()]
}

impl Default for ExclusionConfig {
    fn default() -> Self {
        Self {
            directories: default_excluded_directories(),
            files: default_excluded_files(),
            extensions: default_excluded_extensions(),
        }
    }
}

impl GrahmConfig {
    /// Loads a configuration from a given file path.
    pub fn load_from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(GrahmError::InvalidPath {
                path: path.to_path_buf(),
                reason: "Configuration file does not exist".to_string(),
            });
        }

        let content = fs::read_to_string(path)?;
        let config: GrahmConfig = toml::from_str(&content)?;
        config.validate()?;
        Ok(config)
    }

    /// Loads a scanner-only `fila.toml` (no `schema_version`, no `[index]`/
    /// `[search]` sections): a legacy `GrahmConfig`-shaped file. Unknown keys
    /// are rejected at every level.
    pub fn load_scanner_only<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        let content = fs::read_to_string(path)?;
        if content.lines().any(|line| {
            let line = line.trim_start();
            !line.starts_with('#') && line.starts_with("schema_version")
        }) {
            return Err(GrahmError::Config(format!(
                "'{}' carries schema_version but is not a full fila.toml",
                path.display()
            )));
        }
        let scanner: ScannerConfig = toml::from_str(&content).map_err(|e| {
            GrahmError::TomlDeserializationMessage(format!(
                "invalid scanner-only config '{}': {e}",
                path.display()
            ))
        })?;
        let config = Self {
            scanner,
            ..Self::default()
        };
        config.validate()?;
        Ok(config)
    }

    /// Locates `fila.toml` in the repository or current directory, or returns default.
    pub fn find_or_default<P: AsRef<Path>>(repo_path: P) -> (Self, Option<PathBuf>) {
        let repo = repo_path.as_ref();
        let repo_config = repo.join("fila.toml");
        if repo_config.is_file() {
            if let Ok(cfg) = Self::load_from_path(&repo_config) {
                return (cfg, Some(repo_config));
            }
        }

        let cwd_config = PathBuf::from("fila.toml");
        if cwd_config.is_file() {
            if let Ok(cfg) = Self::load_from_path(&cwd_config) {
                return (cfg, Some(cwd_config));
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
                .unwrap_or("fila.toml");
            bak.set_file_name(format!("{}.bak", filename));
            fs::copy(p, &bak)?;
            Some(bak)
        } else {
            None
        };
        self.save_to_path(p)?;
        Ok(backup)
    }

    /// Validates configuration values.
    pub fn validate(&self) -> Result<()> {
        self.scanner.validate()?;
        Ok(())
    }
}

impl ScannerConfig {
    /// Validates scanner values.
    pub fn validate(&self) -> Result<()> {
        if self.max_file_size_mb == 0 {
            return Err(GrahmError::Config(
                "max_file_size_mb must be greater than 0".to_string(),
            ));
        }
        if self.max_file_size_mb > 10_000 {
            return Err(GrahmError::Config(
                "max_file_size_mb cannot exceed 10,000 MB (10 GB)".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_init_default_creates_file() {
        let dir = tempdir().unwrap();
        let created = init_default(dir.path(), false).expect("Init should succeed");
        assert!(created.is_file());
        assert!(created.ends_with("fila.toml"));

        // Second init without force must fail safely
        assert!(init_default(dir.path(), false).is_err());

        // Second init with force must succeed
        assert!(init_default(dir.path(), true).is_ok());
    }

    #[test]
    fn test_init_default_toml_target() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("custom.toml");
        let created = init_default(&target, false).expect("Init should succeed");
        assert_eq!(created, target);
        assert!(target.is_file());
    }

    #[test]
    fn test_default_config_validity() {
        let config = GrahmConfig::default();
        assert!(config.validate().is_ok());
        assert!(!config.scanner.follow_symlinks);
        assert_eq!(config.scanner.max_file_size_mb, 100);
        assert!(config.scanner.calculate_hashes);
        assert!(config
            .scanner
            .exclusions
            .directories
            .contains(&".git".to_string()));
    }

    #[test]
    fn test_serialization_roundtrip() {
        let config = GrahmConfig::default();
        let serialized = toml::to_string_pretty(&config).expect("Serialize to TOML");
        let deserialized: GrahmConfig = toml::from_str(&serialized).expect("Deserialize from TOML");
        assert_eq!(config, deserialized);
    }

    #[test]
    fn test_invalid_max_file_size() {
        let mut config = GrahmConfig::default();
        config.scanner.max_file_size_mb = 0;
        assert!(config.validate().is_err());
    }

    #[test]
    fn test_deny_unknown_fields() {
        assert!(toml::from_str::<GrahmConfig>("bogus = 1\n").is_err());
        assert!(toml::from_str::<GrahmConfig>("[scanner]\nbogus = 1\n").is_err());
        assert!(
            toml::from_str::<GrahmConfig>("[scanner.exclusions]\nbogus = 1\n").is_err(),
            "unknown keys must be rejected at every nesting level"
        );
    }

    #[test]
    fn test_load_scanner_only() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("scanner.toml");
        fs::write(&path, "max_file_size_mb = 42\n").unwrap();
        let config = GrahmConfig::load_scanner_only(&path).expect("scanner-only file must load");
        assert_eq!(config.scanner.max_file_size_mb, 42);
        assert_eq!(config.schema_version, default_config_schema_version());
    }

    #[test]
    fn test_load_scanner_only_rejects_full_schema() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("full.toml");
        fs::write(
            &path,
            "[scanner]\nmax_file_size_mb = 42\n\n[index]\nenrich = true\n",
        )
        .unwrap();
        assert!(GrahmConfig::load_scanner_only(&path).is_err());
    }

    #[test]
    fn test_load_scanner_only_rejects_unknown_keys() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("typo.toml");
        fs::write(&path, "max_file_sizee_mb = 42\n").unwrap();
        assert!(GrahmConfig::load_scanner_only(&path).is_err());
    }
}
