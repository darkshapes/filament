// SPDX-License-Identifier: blessing

//! Config schema tests: `fila.toml` parsing, validation, discovery, and init/merge.

use std::fs;

use dgrep::chunker::DEFAULT_MAX_FILE_SIZE;
use fila_cli::config::{
    init_default, FilaConfig, IndexConfig, InitOutcome, ScannerConfig, SearchConfig,
    CONFIG_FILENAME, CONFIG_SCHEMA_VERSION,
};
use tempfile::tempdir;

fn default_max_file_size_mb() -> u64 {
    (DEFAULT_MAX_FILE_SIZE / (1024 * 1024)) as u64
}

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
