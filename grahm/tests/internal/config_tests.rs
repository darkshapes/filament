// SPDX-License-Identifier: blessing

//! Internal tests for the `config` module.
//!
//! Included from `config/mod.rs` via `#[path]`, so tests keep access to the
//! module's private items (`default_config_schema_version`).

use crate::config::{default_config_schema_version, init_default, GrahmConfig};
use std::fs;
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
