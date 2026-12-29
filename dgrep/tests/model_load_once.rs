//! One ONNX session, one load banner.
//!
//! The reported defect: `fila search --update` printed the model-load banner
//! twice, because `search` built an `EmbeddingService` for the query and
//! `dgrep::sync` built a second one for the changed files. Two invariants are
//! pinned here:
//!
//! 1. the banner is one-shot per process (`embed::announce`), so a shared service
//!    cannot repeat it however many call sites construct one;
//! 2. `sync` borrows the caller's service instead of constructing its own, and the
//!    batch size is a required argument rather than a hard-coded 32.
//!
//! Banner text is the contract, so it is counted from a child process:
//! `info_print!` writes to the process's own stdout, which an in-process test
//! cannot read without fd plumbing. Cases needing model weights skip when the
//! model is not cached.

use std::path::Path;
use std::process::{Command, Stdio};

use dgrep::embed::{reset_announcement, BatchTuning, EmbeddingService, ModelType};
use dgrep::paths::Paths;
use serial_test::serial;

const BANNER: &str = "Loading embedding model:";

/// Scratch state root plus the real model cache (weights are shared, read-only).
fn scratch_paths(dir: &Path) -> Paths {
    Paths::new(
        dir.join("state"),
        Paths::from_env().model_cache().to_path_buf(),
    )
}

/// Build a service, or `None` when the model is absent (cases skip).
fn service(model: ModelType, paths: &Paths) -> Option<EmbeddingService> {
    match EmbeddingService::with_model_and_paths(model, paths, &BatchTuning::default()) {
        Ok(service) => Some(service),
        Err(e) => {
            eprintln!("skipping: embedding model unavailable: {e}");
            None
        }
    }
}

/// Production half of a source file (before its first `#[cfg(test)]`).
fn production_source(rel_path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel_path);
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    src.split("#[cfg(test)]").next().unwrap_or(&src).to_string()
}

/// Child payload: construct two services in one process, so the parent can count
/// the banner on a real stdout fd. Run only via `--ignored` from the test below;
/// the `#[ignore]` keeps it out of the default run.
#[test]
#[serial]
#[ignore = "child payload, driven by two_constructed_services_announce_the_model_once"]
fn child_constructs_two_services() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = scratch_paths(dir.path());
    let model = ModelType::AllMiniLML6V2Q;

    let _first = service(model, &paths);
    let _second = service(model, &paths);
}

#[test]
#[serial]
fn two_constructed_services_announce_the_model_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = scratch_paths(dir.path());
    if service(ModelType::AllMiniLML6V2Q, &paths).is_none() {
        return;
    }

    let stdout = Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "--exact",
            "child_constructs_two_services",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .expect("could not re-run the test binary as a child");
    let stdout = String::from_utf8_lossy(&stdout.stdout).to_string();

    let banners = stdout.matches(BANNER).count();
    assert_eq!(
        banners, 1,
        "two service constructions in one process must print the load banner once; \
         got {banners} in:\n{stdout}"
    );
}

#[test]
#[serial]
fn announce_gate_is_one_shot_and_rearmable() {
    reset_announcement();
    assert!(
        dgrep::embed::first_load(),
        "the first load after a reset must announce"
    );
    assert!(
        !dgrep::embed::first_load(),
        "a later load in the same process must stay silent"
    );
}

#[test]
fn sync_borrows_the_caller_service() {
    let production = production_source("src/sync/mod.rs");
    assert!(
        !production.contains("EmbeddingService::with_model_and_paths"),
        "sync must not build its own embedding service"
    );
    assert!(
        !production.contains("FastEmbedder"),
        "sync must not build its own embedder"
    );
    assert!(
        production.contains("embedding_service: &mut EmbeddingService"),
        "sync must borrow the caller's service"
    );
}

#[test]
fn batch_size_has_no_hard_coded_default() {
    let production = production_source("src/embed/batch.rs");
    assert!(
        !production.contains("with_batch_size"),
        "the batch size must be a required argument, not an optional override"
    );
    assert!(
        !production.contains("batch_size: 32"),
        "no hard-coded default batch size"
    );
}

#[test]
#[serial]
fn service_slices_at_the_resolved_batch_size() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = scratch_paths(dir.path());
    let Some(service) = service(ModelType::AllMiniLML6V2Q, &paths) else {
        return;
    };
    // Default tuning: whatever the plan resolved to, the batch layer must use it.
    let plan = dgrep::embed::resolve_batch_plan(
        &BatchTuning::default(),
        service.dimensions(),
        std::env::var(dgrep::embed::BATCH_SIZE_ENV).ok().as_deref(),
        dgrep::embed::available_memory_mb(),
    );
    assert_eq!(
        service.batch_size(),
        plan.size,
        "the batch layer must slice at the resolved plan size, not a constant"
    );
}
