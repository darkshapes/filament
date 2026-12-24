//! Binary-level CLI surface tests for the `fila index`/`fila model` subcommand
//! groups (plan: .plans/cli-index-subcommands.md).
//!
//! These exercise the parsed CLI, not the library: bare groups must print help
//! and exit 2, `model list` must be gone (hard break), and `index init` must
//! refuse to touch an existing store without `--force`. The destructive
//! wipe path (y/N prompt on a TTY) is not testable here — a spawned process
//! has no controlling terminal — and is covered manually by `just verify-cli`.
//!
//! Index-building steps are ml-gated (ONNX runtime + model weights); the
//! refuse/cancel logic is tested without building an index by planting a
//! bare `.fila.db` directory, which is all the existence check looks at.

use std::process::{Command, Output};

fn fila(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fila"))
        .args(args)
        .output()
        .expect("failed to spawn fila")
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A repo with a planted (empty) `.fila.db`: enough for the existence check,
/// never opened, so no ONNX runtime is needed.
fn repo_with_planted_db() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".fila.db")).unwrap();
    std::fs::write(
        dir.path().join("fila.toml"),
        "[index]\nmodel = \"minilm-l6-q\"\n",
    )
    .unwrap();
    dir
}

#[test]
fn bare_command_groups_print_help_and_exit_2() {
    for group in ["index", "model", "config"] {
        let out = fila(&[group]);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`fila {group}` bare must exit 2"
        );
        let text = format!("{}{}", stdout_of(&out), stderr_of(&out));
        assert!(
            text.contains("Usage:"),
            "`fila {group}` bare must print help"
        );
    }
}

#[test]
fn model_list_is_removed() {
    let out = fila(&["model", "list"]);
    assert_ne!(
        out.status.code(),
        Some(0),
        "`fila model list` must be a hard error"
    );
    let text = format!("{}{}", stderr_of(&out), stdout_of(&out));
    assert!(
        text.contains("invalid") || text.contains("unrecognized"),
        "unexpected error: {text}"
    );
}

#[test]
fn index_init_refuses_existing_index_without_force() {
    let repo = repo_with_planted_db();
    let out = fila(&["index", "init", repo.path().to_str().unwrap()]);
    assert_ne!(out.status.code(), Some(0), "must refuse without --force");
    let err = stderr_of(&out);
    assert!(
        err.contains("already exists") && err.contains("--force"),
        "error must point at --force: {err}"
    );
    assert!(
        repo.path().join(".fila.db").is_dir(),
        "the existing store must survive"
    );
}

#[test]
fn index_init_force_without_tty_refuses() {
    let repo = repo_with_planted_db();
    let mut child = Command::new(env!("CARGO_BIN_EXE_fila"));
    child
        .args(["index", "init", "--force", repo.path().to_str().unwrap()])
        .stdin(std::process::Stdio::null());
    let out = child.output().expect("failed to spawn fila");
    assert_ne!(
        out.status.code(),
        Some(0),
        "non-interactive --force must refuse"
    );
    let err = stderr_of(&out);
    assert!(
        err.contains("without a terminal"),
        "error must explain the TTY requirement: {err}"
    );
    assert!(
        repo.path().join(".fila.db").is_dir(),
        "the store must survive"
    );
}

#[test]
fn index_show_without_index_errors_clearly() {
    let repo = tempfile::tempdir().unwrap();
    let out = fila(&["index", "show", repo.path().to_str().unwrap()]);
    assert_ne!(out.status.code(), Some(0));
    let err = stderr_of(&out);
    assert!(
        err.contains("no dgrep database found") && err.contains("fila index init"),
        "error must name the fix: {err}"
    );
}

#[test]
fn index_show_with_existing_but_unopenable_store_reports_open_failure() {
    // A planted bare directory is not a valid LMDB store; stats must say the
    // index exists but could not be opened, never "run fila index init".
    let repo = repo_with_planted_db();
    let out = fila(&["index", "show", repo.path().to_str().unwrap()]);
    assert_ne!(out.status.code(), Some(0));
    let err = stderr_of(&out);
    assert!(
        err.contains("exists but could not be opened"),
        "must distinguish open failure from missing index: {err}"
    );
}
