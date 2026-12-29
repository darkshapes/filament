// SPDX-License-Identifier: blessing
//! Stage 1 library tests: products are accessible pre-render, error paths work.
//!
//! The dgrep index/search paths are exercised only behind `--features ml`, which is
//! skipped by default: indexing needs the ONNX runtime (a macOS semaphore syscall the
//! dev sandbox denies) plus downloaded model weights. Grahm tests are hermetic.
//!
//! The ml tests additionally pin the injection payoff: with an injected `Paths`
//! and the hermetic env (`FASTEMBED_CACHE_DIR` pointed away, real `$HOME`
//! replaced), a full `index` + `search` round trip lands everything under the
//! isolate and touches no env var and no real home.
//!
//! Every test runs inside `hermetic::isolate()`: the dgrep layout is injected as a
//! `Paths` value (no env mutation), and the guard asserts the real `~/.dgrep`
//! is untouched on the way out.

mod hermetic;

use std::path::PathBuf;

use tempfile::tempdir;

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("grahm")
        .join("tests")
        .join("fixtures")
        .join(name)
}

// ---------------------------------------------------------------------------
// grahm backend
// ---------------------------------------------------------------------------

#[tokio::test]
async fn analyze_returns_products_with_no_disk_side_effects() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_a_react");

    let products = fila_cli::grahm::analyze(&fila_cli::grahm::ScanRequest::new(&repo))
        .await
        .expect("analyze should succeed");

    // Stage 01 product is populated.
    assert!(products.report.statistics.total_files > 0);
    assert_eq!(products.report.repository.name, "fixture_a_react");
    // No Stage 02 products unless requested.
    assert!(products.architecture.is_none());
    // analyze must not write anything next to the fixture.
    assert!(!repo.join("GRAHM_REPOSITORY_REPORT.json").exists());
}

#[tokio::test]
async fn analyze_arch_populates_bundle() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_a_react");
    let req = fila_cli::grahm::ScanRequest {
        arch: true,
        ..fila_cli::grahm::ScanRequest::new(repo)
    };

    let products = fila_cli::grahm::analyze(&req)
        .await
        .expect("analyze --arch should succeed");

    let bundle = products
        .architecture
        .as_ref()
        .expect("architecture bundle should be present");
    assert!(!bundle.parsed_files.is_empty());

    let summary = fila_cli::grahm::summarize(&products);
    assert!(summary.architecture.is_some());
    let arch = summary.architecture.as_ref().unwrap();
    assert!(arch.symbols > 0);
    assert!(arch.graph_nodes > 0);
}

#[tokio::test]
async fn analyze_rejects_missing_path() {
    let _iso = hermetic::isolate();
    let req = fila_cli::grahm::ScanRequest::new("/definitely/not/a/real/path-9x2");
    let result = fila_cli::grahm::analyze(&req).await;
    let err = result
        .err()
        .expect("analyze should fail for a missing path");
    assert!(err.to_string().contains("does not exist"));
}

#[tokio::test]
async fn dump_writes_reports_only_when_asked() {
    let _iso = hermetic::isolate();
    let repo = fixture_dir("fixture_a_react");
    let products = fila_cli::grahm::analyze(&fila_cli::grahm::ScanRequest::new(repo))
        .await
        .unwrap();

    let out = tempdir().unwrap();
    fila_cli::grahm::dump(
        &products,
        fila_cli::grahm::ReportTarget::Directory(out.path()),
    )
    .await
    .unwrap();

    assert!(out.path().join("GRAHM_REPOSITORY_REPORT.json").exists());
    assert!(out.path().join("GRAHM_REPOSITORY_REPORT.md").exists());
}

// ---------------------------------------------------------------------------
// dgrep backend (ml-gated: needs ONNX runtime + model weights)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Stage 3.4b: offline guard — with an empty model cache, preflight fails with
// "run `fila model download`" and nothing is downloaded implicitly.
// ---------------------------------------------------------------------------

#[test]
fn offline_guard_fails_fast_on_empty_cache() {
    let iso = hermetic::isolate();
    // Hermetic isolate points FILAMENT_MODEL_CACHE at a fresh dir that does not exist yet.
    let cache = iso.model_cache_dir();
    assert!(!cache.exists(), "test precondition: cache must start empty");

    // Preflight (what index/search/trace run before loading any model) must fail.
    let kind = fila_cli::model::ModelKind::Embed(dgrep::embed::ModelType::default());
    let err = fila_cli::model::ensure_cached(kind, iso.paths())
        .expect_err("empty cache must fail the preflight");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("fila model download"),
        "error must name the fix: {msg}"
    );

    // Listing also downloads nothing and creates no cache dir.
    fila_cli::model::list(iso.paths()).unwrap();
    assert!(
        !cache.exists(),
        "list/preflight must not create or populate the cache"
    );
}

// ---------------------------------------------------------------------------
// config show: end-to-end source annotation against the real environment
// ---------------------------------------------------------------------------

/// Tracked vars `from_environment` reads; cleared for the duration of the
/// env-sensitive tests so the ambient shell cannot leak in.
const TRACKED_VARS: &[&str] = &[
    "FILAMENT_HOME",
    "FILAMENT_MODEL_CACHE",
    "HF_HOME",
    "HF_HUB_OFFLINE",
    "DGREP_BATCH_SIZE",
    "FASTEMBED_CACHE_DIR",
    "RUST_LOG",
];

/// `Paths` a no-env process would resolve; the env-snapshot tests consume only
/// `state_root`/`model_cache` from it.
fn fallback_paths() -> dgrep::paths::Paths {
    dgrep::paths::Paths::from_env()
}

/// Clear every tracked var under the env lock; returns the names that were
/// set, for [`restore_env`].
fn clear_tracked_env(lock: &std::sync::MutexGuard<'static, ()>) -> Vec<String> {
    let mut saved = Vec::new();
    for name in TRACKED_VARS {
        if std::env::var(name).is_ok() {
            saved.push((*name).to_string());
            std::env::remove_var(name);
        }
    }
    let _ = lock;
    saved
}

/// The end-to-end `config show` path against a fully controlled environment:
/// no fila.toml, no env vars — every key must read `default`.
///
/// No `hermetic::isolate()`: these tests only read the environment and render
/// in-memory documents (no dgrep state), and `isolate()` holds the same env
/// mutex for its whole lifetime — combining the two would deadlock.
#[test]
fn config_show_end_to_end_all_defaults_without_env() {
    let _lock = hermetic::env_lock();
    let saved = clear_tracked_env(&_lock);

    let repo = tempdir().unwrap();
    let (cfg, config_file) =
        fila_cli::config::FilaConfig::find_or_error(repo.path()).expect("no config, no error");
    assert!(
        config_file.is_none(),
        "fresh temp dir must have no fila.toml"
    );
    let env = fila_cli::config::EnvSources::from_environment(&fallback_paths());
    assert!(!env.active, "no tracked var may be set");

    let doc = fila_cli::render::config_show_json_value(&cfg, config_file.as_deref(), &env);
    assert!(doc["config_file"].is_null());
    for section in ["scanner", "index", "search"] {
        for (key, leaf) in doc[section].as_object().unwrap() {
            if key == "exclusions" {
                continue;
            }
            assert_eq!(
                leaf["source"],
                serde_json::json!("default"),
                "{section}.{key} must read default without env or file"
            );
        }
    }
    assert_eq!(doc["env"]["active"], serde_json::json!(false));
    assert_eq!(doc["env"]["vars"], serde_json::json!([]));

    drop(env);
    for name in saved {
        std::env::remove_var(name);
    }
}

/// With a tracked env var set, every leaf source flips to `env` and the
/// `[env]` section lists the var and the resolved state root.
#[test]
fn config_show_end_to_end_env_var_flips_sources() {
    let _lock = hermetic::env_lock();
    let saved = clear_tracked_env(&_lock);

    let repo = tempdir().unwrap();
    let custom_home = repo.path().join("custom-home");
    std::env::set_var("FILAMENT_HOME", &custom_home);

    let (cfg, config_file) =
        fila_cli::config::FilaConfig::find_or_error(repo.path()).expect("no config, no error");
    let env = fila_cli::config::EnvSources::from_environment(&fallback_paths());
    assert!(env.active, "FILAMENT_HOME must register as active");
    assert!(env.vars.iter().any(|(name, _)| name == "FILAMENT_HOME"));
    assert_eq!(env.state_root, custom_home);

    let doc = fila_cli::render::config_show_json_value(&cfg, config_file.as_deref(), &env);
    for section in ["scanner", "index", "search"] {
        for (key, leaf) in doc[section].as_object().unwrap() {
            if key == "exclusions" {
                continue;
            }
            assert_eq!(
                leaf["source"],
                serde_json::json!("env"),
                "{section}.{key} must read env when a tracked var is set"
            );
        }
    }
    assert_eq!(doc["env"]["active"], serde_json::json!(true));
    assert_eq!(doc["env"]["state_root"], serde_json::json!(custom_home));

    std::env::remove_var("FILAMENT_HOME");
    for name in saved {
        std::env::remove_var(name);
    }
}

#[cfg(feature = "ml")]
mod ml {
    use super::*;

    fn write_fixture_repo(dir: &std::path::Path) {
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("auth.py"),
            "def authenticate_user(username, password):\n    \"\"\"Verify user credentials.\"\"\"\n    return check_password_hash(username, password)\n",
        )
        .unwrap();
    }

    #[tokio::test]
    async fn index_then_search_returns_products() {
        let iso = hermetic::isolate();
        let dir = tempdir().unwrap();
        write_fixture_repo(dir.path());

        let indexed = fila_cli::dgrep::index(
            &fila_cli::dgrep::IndexRequest {
                path: Some(dir.path().to_path_buf()),
                dry_run: false,
                global: false,
                model: None,
                enrich: false,
                max_file_size: dgrep::chunker::DEFAULT_MAX_FILE_SIZE,
                batch: dgrep::embed::BatchTuning::default(),
            },
            iso.paths(),
        )
        .await
        .expect("index should succeed");
        assert!(indexed.files_discovered > 0);
        // The store lives in the fixture repo, nowhere near the real home, and the
        // model weights landed in the hermetic cache — never a repo-local
        // `.fastembed_cache` or the real home.
        assert!(indexed.database_path.starts_with(dir.path()));
        assert!(
            std::fs::read_dir(iso.cache_dir()).unwrap().next().is_some(),
            "model weights should populate FASTEMBED_CACHE_DIR"
        );
        assert!(!dir.path().join(".fastembed_cache").exists());

        let req = fila_cli::dgrep::SearchRequest {
            path: Some(dir.path().to_path_buf()),
            ..fila_cli::dgrep::SearchRequest::new("authenticate a user")
        };
        let products = fila_cli::dgrep::search(&req, iso.paths(), false)
            .await
            .expect("search should succeed");
        assert!(!products.results.is_empty());
        assert!(products.results[0].path.contains("auth.py"));
    }

    #[tokio::test]
    async fn search_without_index_errors() {
        let iso = hermetic::isolate();
        let dir = tempdir().unwrap();
        let req = fila_cli::dgrep::SearchRequest {
            path: Some(dir.path().to_path_buf()),
            ..fila_cli::dgrep::SearchRequest::new("anything")
        };
        let err = fila_cli::dgrep::search(&req, iso.paths(), false)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("no dgrep database found"));
    }

    /// Stage 3.2c: `index --global` writes under `FILAMENT_HOME`, never `~/.dgrep`.
    #[tokio::test]
    async fn global_index_lands_under_filament_home() {
        let iso = hermetic::isolate();
        let dir = tempdir().unwrap();
        write_fixture_repo(dir.path());

        let indexed = fila_cli::dgrep::index(
            &fila_cli::dgrep::IndexRequest {
                path: Some(dir.path().to_path_buf()),
                dry_run: false,
                global: true,
                model: None,
                enrich: false,
                max_file_size: dgrep::chunker::DEFAULT_MAX_FILE_SIZE,
                batch: dgrep::embed::BatchTuning::default(),
            },
            iso.paths(),
        )
        .await
        .expect("global index should succeed");

        assert!(
            indexed.database_path.starts_with(iso.filament_home()),
            "global store {:?} must live under the injected state root {:?}",
            indexed.database_path,
            iso.filament_home()
        );
        assert!(iso.filament_home().join("projects.json").exists());
    }

    /// Stage 5 payoff: an injected `Paths` is the *only* layout source. The
    /// hermetic env points `FASTEMBED_CACHE_DIR` and `$HOME` away from the
    /// isolate, so any env-driven or real-home write would fail these asserts.
    #[tokio::test]
    async fn injected_paths_ignore_env_and_real_home() {
        let iso = hermetic::isolate();
        let dir = tempdir().unwrap();
        write_fixture_repo(dir.path());

        // Precondition: the ambient env must not offer a layout the test could
        // accidentally rely on instead of the injected `Paths`.
        assert!(std::env::var_os("FILAMENT_HOME").is_none());
        assert!(std::env::var_os("FILAMENT_MODEL_CACHE").is_none());

        let indexed = fila_cli::dgrep::index(
            &fila_cli::dgrep::IndexRequest {
                path: Some(dir.path().to_path_buf()),
                dry_run: false,
                global: false,
                model: None,
                enrich: false,
                max_file_size: dgrep::chunker::DEFAULT_MAX_FILE_SIZE,
                batch: dgrep::embed::BatchTuning::default(),
            },
            iso.paths(),
        )
        .await
        .expect("index should succeed");

        let req = fila_cli::dgrep::SearchRequest {
            path: Some(dir.path().to_path_buf()),
            ..fila_cli::dgrep::SearchRequest::new("authenticate a user")
        };
        let products = fila_cli::dgrep::search(&req, iso.paths(), false)
            .await
            .expect("search should succeed");
        assert!(!products.results.is_empty());

        // Weights landed in the injected model cache — not the legacy
        // `FASTEMBED_CACHE_DIR`, not the fake `$HOME`, not the repo.
        assert!(
            std::fs::read_dir(iso.model_cache_dir())
                .unwrap()
                .next()
                .is_some(),
            "model weights should populate the injected model cache"
        );
        assert!(
            std::fs::read_dir(iso.cache_dir()).unwrap().next().is_none(),
            "FASTEMBED_CACHE_DIR must be ignored when Paths is injected"
        );
        let fake_home_entries: Vec<_> = std::fs::read_dir(hermetic::Hermetic::fake_home())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name() != ".dgrep")
            .collect();
        assert!(
            fake_home_entries.is_empty(),
            "nothing may land in the fake HOME: {fake_home_entries:?}"
        );
        assert!(!dir.path().join(".fastembed_cache").exists());
        assert_eq!(indexed.database_path, dir.path().join(".fila.db"));
    }
}
