// SPDX-License-Identifier: blessing
//! Check-mode, drift, and arg-parsing tests for docs-gen.

mod common;

use common::{args, index, read, rendered, setup, snippet, write};
use docs_gen::cli;
use tempfile::TempDir;

fn check_workspace(tmp: &TempDir) {
    snippet(tmp, "install", "Install steps.");
    snippet(
        tmp,
        "caution",
        "> [!CAUTION]\n> Regenerate with `just docs`.",
    );
    index(
        tmp,
        "[outputs.readme]\npath = \"README.md\"\ninclude = [\"install\"]\n",
    );
}

#[test]
fn check_clean_after_write() {
    let tmp = setup();
    check_workspace(&tmp);
    let r = rendered(&tmp);
    cli::write_all(tmp.path(), &r).unwrap();
    assert!(cli::drift(tmp.path(), &r).is_empty());
}

#[test]
fn drift_reported_without_writing() {
    let tmp = setup();
    check_workspace(&tmp);
    let r = rendered(&tmp);
    cli::write_all(tmp.path(), &r).unwrap();
    write(tmp.path(), "README.md", "hand edited\n");
    let drift = cli::drift(tmp.path(), &r);
    assert_eq!(drift, vec!["README.md".to_string()]);
    assert_eq!(read(tmp.path(), "README.md"), "hand edited\n");
}

#[test]
fn missing_target_reports_drift() {
    let tmp = setup();
    check_workspace(&tmp);
    let r = rendered(&tmp);
    assert_eq!(
        cli::drift(tmp.path(), &r),
        vec!["README.md (missing)".to_string()]
    );
    assert!(!tmp.path().join("README.md").exists());
}

#[test]
fn empty_manifest_is_clean() {
    let tmp = setup();
    index(&tmp, "[outputs]\n");
    let r = rendered(&tmp);
    assert!(r.is_empty());
    assert!(cli::drift(tmp.path(), &r).is_empty());
}

#[test]
fn bad_flag_rejected() {
    assert!(cli::parse_args(&args(&["--bogus"])).is_err());
    let ok = cli::parse_args(&args(&["--check"])).unwrap();
    assert!(ok.check);
    let ok = cli::parse_args(&args(&["--root", "/tmp"])).unwrap();
    assert_eq!(ok.root, std::path::PathBuf::from("/tmp"));
}
