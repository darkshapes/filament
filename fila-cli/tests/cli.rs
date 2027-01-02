// SPDX-License-Identifier: blessing
//! Binary-level CLI surface tests for the `fila index`/`fila model` subcommand
//! groups (plan: .plans/cli-index-subcommands.md).
//!
//! These exercise the parsed CLI, not the library: bare groups must print help
//! and exit 2, `model list` must be gone (hard break), and `index init` must
//! refuse to touch an existing store without `--force`. The destructive
//! wipe path (y/N prompt on a TTY) is covered in `tests/interactive.rs` via a
//! pseudo-terminal; only the non-TTY refusal is testable from a plain spawn.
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
fn bare_search_prints_help_and_exit_2() {
    let out = fila(&["search"]);
    assert_eq!(out.status.code(), Some(2), "`fila search` bare must exit 2");
    let text = format!("{}{}", stdout_of(&out), stderr_of(&out));
    assert!(
        text.contains("Usage:") && text.contains("[OPTIONS] <QUERY>"),
        "`fila search` bare must print help: {text}"
    );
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
fn model_path_is_removed() {
    let out = fila(&["model", "path"]);
    assert_ne!(
        out.status.code(),
        Some(0),
        "`fila model path` must be a hard error (replaced by `model show -l`)"
    );
    let text = format!("{}{}", stderr_of(&out), stdout_of(&out));
    assert!(
        text.contains("invalid") || text.contains("unrecognized"),
        "unexpected error: {text}"
    );
}

/// Spawn fila with a hermetic model cache; HF_HOME removed so
/// `effective_cache_dir` falls through to FILAMENT_MODEL_CACHE.
fn fila_with_model_cache(args: &[&str], cache: &std::path::Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fila"))
        .args(args)
        .env("FILAMENT_MODEL_CACHE", cache)
        .env_remove("HF_HOME")
        .output()
        .expect("failed to spawn fila")
}

#[test]
fn model_show_locate_prints_cache_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("models");
    let expected = cache.display().to_string();

    let out = fila_with_model_cache(&["model", "show", "-l"], &cache);
    assert!(
        out.status.success(),
        "text locate must succeed: {}",
        stderr_of(&out)
    );
    let text = stdout_of(&out);
    let mut lines = text.trim().lines();
    assert_eq!(lines.next(), Some(expected.as_str()));
    assert!(
        lines.next().is_none(),
        "text locate must be exactly one line: {text:?}"
    );

    let out = fila_with_model_cache(&["model", "show", "-l", "-f", "json"], &cache);
    assert!(
        out.status.success(),
        "json locate must succeed: {}",
        stderr_of(&out)
    );
    let doc: serde_json::Value =
        serde_json::from_str(&stdout_of(&out)).expect("json locate must parse");
    assert_eq!(
        doc["cache_dir"],
        serde_json::json!(expected),
        "json locate must pin cache_dir: {doc}"
    );
    let keys: Vec<&str> = doc
        .as_object()
        .expect("json locate must be an object")
        .keys()
        .map(String::as_str)
        .filter(|k| *k != "schema_version")
        .collect();
    assert_eq!(keys, ["cache_dir"], "json locate key set must be pinned");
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

// ---------------------------------------------------------------------------
// `search --blast` flag contract (fails before any index/model access)
// ---------------------------------------------------------------------------

/// Every edge kind `--via` accepts; an error naming a bad entry must list them.
const VIA_KINDS: [&str; 5] = [
    "imports",
    "calls",
    "routes_to",
    "inherits_from",
    "depends_on",
];

#[test]
fn trace_subcommand_is_removed() {
    let out = fila(&["trace", "q"]);
    assert_ne!(
        out.status.code(),
        Some(0),
        "`fila trace` must be gone: blast rides on `search --blast`"
    );
    let text = format!("{}{}", stderr_of(&out), stdout_of(&out));
    assert!(
        text.contains("unrecognized subcommand"),
        "unexpected error: {text}"
    );
}

#[test]
fn blast_tuning_flags_require_the_blast_flag() {
    // clap `requires`: each tuning flag alone is a hard error, not a silent no-op.
    let lone: [&[&str]; 3] = [&["--depth", "2"], &["--seed-entry"], &["--via", "calls"]];
    for flag in lone {
        let mut args = vec!["search"];
        args.extend_from_slice(flag);
        args.push("q");
        let out = fila(&args);
        let label = flag[0];
        assert_ne!(
            out.status.code(),
            Some(0),
            "`{label}` without --blast must error"
        );
        let text = format!("{}{}", stderr_of(&out), stdout_of(&out));
        assert!(text.contains("--blast"), "error must name --blast: {text}");
    }
}

#[test]
fn search_via_unknown_kind_errors_listing_valid_options() {
    let out = fila(&["search", "--blast", "--via", "bogus", "q"]);
    assert_ne!(out.status.code(), Some(0));
    let err = stderr_of(&out);
    assert!(
        err.contains("bogus"),
        "error must echo the bad entry: {err}"
    );
    for kind in VIA_KINDS {
        assert!(err.contains(kind), "error omits valid kind {kind}: {err}");
    }
}

#[test]
fn search_via_contains_errors_with_distinct_message() {
    let out = fila(&["search", "--blast", "--via", "contains", "q"]);
    assert_ne!(out.status.code(), Some(0));
    let err = stderr_of(&out);
    assert!(
        !err.contains("unknown edge kind"),
        "contains must not read as an unknown kind: {err}"
    );
    assert!(err.contains("contains"), "error must echo the entry: {err}");
    for kind in VIA_KINDS {
        assert!(err.contains(kind), "error omits valid kind {kind}: {err}");
    }
}

#[test]
fn search_via_empty_entry_errors() {
    let out = fila(&["search", "--blast", "--via", "imports,,calls", "q"]);
    assert_ne!(out.status.code(), Some(0));
    let err = stderr_of(&out);
    assert!(
        err.contains("empty entry"),
        "error must explain the empty entry: {err}"
    );
}

#[test]
fn search_filter_glob_invalid_pattern_errors() {
    let out = fila(&["search", "--filter-glob", "src/[a", "q"]);
    assert_ne!(out.status.code(), Some(0));
    let err = stderr_of(&out);
    assert!(
        err.contains("--filter-glob"),
        "error must name the flag: {err}"
    );
    assert!(err.contains("src/[a"), "error must echo the pattern: {err}");
}

#[test]
fn report_filter_glob_invalid_pattern_errors() {
    let repo = tempfile::tempdir().unwrap();
    let out = fila(&[
        "report",
        "--filter-glob",
        "src/[a",
        repo.path().to_str().unwrap(),
    ]);
    assert_ne!(out.status.code(), Some(0));
    let err = stderr_of(&out);
    assert!(
        err.contains("--filter-glob"),
        "error must name the flag: {err}"
    );
    assert!(err.contains("src/[a"), "error must echo the pattern: {err}");
}

#[test]
fn report_ignore_flag_is_removed() {
    let out = fila(&["report", "-i", "x"]);
    assert_ne!(out.status.code(), Some(0));
    let text = format!("{}{}", stderr_of(&out), stdout_of(&out));
    assert!(
        text.contains("unexpected argument") || text.contains("unrecognized"),
        "unexpected error: {text}"
    );
}

// ---------------------------------------------------------------------------
// `report` filters: end-to-end on a temp repo (no index/model needed)
// ---------------------------------------------------------------------------

#[test]
fn report_filters_narrow_summary_counts() {
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir(repo.path().join("keep")).unwrap();
    std::fs::create_dir(repo.path().join("other")).unwrap();
    std::fs::write(repo.path().join("keep/a.txt"), "aa").unwrap();
    std::fs::write(repo.path().join("other/b.txt"), "bbb").unwrap();
    std::fs::write(repo.path().join("other/c.md"), "cccc").unwrap();

    let out = fila(&[
        "report",
        "--filter-path",
        "keep",
        "--filter-glob",
        "**/*.txt",
        "-f",
        "json",
        "-q",
        repo.path().to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "filtered report must succeed: {}",
        stderr_of(&out)
    );
    let doc: serde_json::Value =
        serde_json::from_str(&stdout_of(&out)).expect("json report must parse");
    let summary = &doc["summary"];
    assert_eq!(summary["total_files"], 1, "only keep/a.txt survives: {doc}");
    assert_eq!(summary["total_bytes"], 2, "only keep/a.txt bytes: {doc}");
}

// NOTE: an empty `.fila.db` directory is a *valid* LMDB environment (heed
// initializes it on open), so `index show` on a planted bare dir succeeds with
// zero chunks rather than failing. The "exists but could not be opened" branch
// in `stats` is real, but constructing a genuinely-corrupt LMDB store
// portably is brittle, so it is not pinned here; the missing-index and
// CLI-surface guarantees above are the cross-platform contract.
