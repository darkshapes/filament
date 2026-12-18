//! Stage 1 library tests: products are accessible pre-render, error paths work.
//!
//! The dgrep index/search paths are exercised only behind `--features ml`, which is
//! skipped by default: indexing needs the ONNX runtime (a macOS semaphore syscall the
//! dev sandbox denies) plus downloaded model weights. Brahm tests are hermetic.

use std::path::PathBuf;

use tempfile::tempdir;

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("brahm")
        .join("fixtures")
        .join(name)
}

// ---------------------------------------------------------------------------
// brahm backend
// ---------------------------------------------------------------------------

#[tokio::test]
async fn analyze_returns_products_with_no_disk_side_effects() {
    let repo = fixture_dir("fixture_a_react");

    let products = fila_cli::brahm::analyze(&fila_cli::brahm::ScanRequest::new(&repo))
        .await
        .expect("analyze should succeed");

    // Stage 01 product is populated.
    assert!(products.report.statistics.total_files > 0);
    assert_eq!(products.report.repository.name, "fixture_a_react");
    // No Stage 02 products unless requested.
    assert!(products.architecture.is_none());
    // analyze must not write anything next to the fixture.
    assert!(!repo.join("BRAHM_REPOSITORY_REPORT.json").exists());
}

#[tokio::test]
async fn analyze_arch_populates_bundle() {
    let repo = fixture_dir("fixture_a_react");
    let req = fila_cli::brahm::ScanRequest {
        arch: true,
        ..fila_cli::brahm::ScanRequest::new(repo)
    };

    let products = fila_cli::brahm::analyze(&req).await.expect("analyze --arch should succeed");

    let bundle = products.architecture.as_ref().expect("architecture bundle should be present");
    assert!(!bundle.parsed_files.is_empty());

    let summary = fila_cli::brahm::summarize(&products);
    assert!(summary.architecture.is_some());
    let arch = summary.architecture.as_ref().unwrap();
    assert!(arch.symbols > 0);
    assert!(arch.graph_nodes > 0);
}

#[tokio::test]
async fn analyze_rejects_missing_path() {
    let req = fila_cli::brahm::ScanRequest::new("/definitely/not/a/real/path-9x2");
    let result = fila_cli::brahm::analyze(&req).await;
    let err = result.err().expect("analyze should fail for a missing path");
    assert!(err.to_string().contains("does not exist"));
}

#[tokio::test]
async fn dump_writes_reports_only_when_asked() {
    let repo = fixture_dir("fixture_a_react");
    let products = fila_cli::brahm::analyze(&fila_cli::brahm::ScanRequest::new(repo))
        .await
        .unwrap();

    let out = tempdir().unwrap();
    fila_cli::brahm::dump(&products, fila_cli::brahm::ReportTarget::Directory(out.path()))
        .await
        .unwrap();

    assert!(out.path().join("BRAHM_REPOSITORY_REPORT.json").exists());
    assert!(out.path().join("BRAHM_REPOSITORY_REPORT.md").exists());
}

// ---------------------------------------------------------------------------
// dgrep backend (ml-gated: needs ONNX runtime + model weights)
// ---------------------------------------------------------------------------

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
        let dir = tempdir().unwrap();
        write_fixture_repo(dir.path());

        let indexed = fila_cli::demongrep::index(&fila_cli::demongrep::IndexRequest {
            path: Some(dir.path().to_path_buf()),
            dry_run: false,
            global: false,
            model: None,
            enrich: false,
        })
        .await
        .expect("index should succeed");
        assert!(indexed.files_discovered > 0);

        let req = fila_cli::demongrep::SearchRequest {
            path: Some(dir.path().to_path_buf()),
            ..fila_cli::demongrep::SearchRequest::new("authenticate a user")
        };
        let products = fila_cli::demongrep::search(&req, false)
        .await
        .expect("search should succeed");
        assert!(!products.results.is_empty());
        assert!(products.results[0].path.contains("auth.py"));
    }

    #[tokio::test]
    async fn search_without_index_errors() {
        let dir = tempdir().unwrap();
        let req = fila_cli::demongrep::SearchRequest {
            path: Some(dir.path().to_path_buf()),
            ..fila_cli::demongrep::SearchRequest::new("anything")
        };
        let err = fila_cli::demongrep::search(&req, false).await.unwrap_err();
        assert!(err.to_string().contains("no demongrep database found"));
    }
}