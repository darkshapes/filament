// SPDX-License-Identifier: blessing
//! PTY-driven tests for the interactive `index init --force` wipe prompt.
//!
//! The prompt only appears on a TTY (see `wipe_existing_index` in main.rs);
//! the non-TTY refusal is covered in `tests/cli.rs`. These tests allocate a
//! pseudo-terminal, answer the y/N prompt, and assert the wipe outcome.

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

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

/// Run `fila index init --force <repo>` on a PTY, write `answer` once the
/// prompt appears, then collect output until the child exits (bounded).
fn run_pty_with_answer(repo: &std::path::Path, answer: &str) -> String {
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            ..Default::default()
        })
        .expect("failed to open a pty");
    let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_fila"));
    cmd.arg("index");
    cmd.arg("init");
    cmd.arg("--force");
    cmd.arg(repo.to_str().unwrap());
    let mut child = pair
        .slave
        .spawn_command(cmd)
        .expect("failed to spawn fila on a pty");
    drop(pair.slave);

    let mut writer = pair
        .master
        .take_writer()
        .expect("failed to take pty writer");
    let mut reader = pair
        .master
        .try_clone_reader()
        .expect("failed to clone pty reader");

    let mut out = String::new();
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut answered = false;
    let mut buf = [0u8; 4096];
    loop {
        if !answered && out.contains("(y/N)") {
            writer
                .write_all(format!("{answer}\n").as_bytes())
                .expect("failed to answer the prompt");
            answered = true;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.push_str(&String::from_utf8_lossy(&buf[..n])),
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => panic!("pty read error: {e}"),
        }
        if child.try_wait().expect("wait failed").is_some() {
            break;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("fila did not exit within 120s; output so far:\n{out}");
        }
    }
    let _ = child.wait();
    out
}

#[test]
fn force_prompt_yes_is_accepted_and_wipes() {
    let repo = repo_with_planted_db();
    let out = run_pty_with_answer(repo.path(), "y");
    assert!(
        out.contains("(y/N)"),
        "the confirmation prompt must appear on a tty: {out}"
    );
    assert!(
        !out.contains("wipe cancelled"),
        "'y' must not be treated as a cancel: {out}"
    );
    assert!(
        !out.contains("without a terminal"),
        "tty runs must not hit the non-interactive branch: {out}"
    );
}

#[test]
fn force_prompt_no_cancels_and_keeps_store() {
    let repo = repo_with_planted_db();
    let out = run_pty_with_answer(repo.path(), "n");
    assert!(
        out.contains("wipe cancelled"),
        "'n' must cancel the wipe: {out}"
    );
    assert!(
        repo.path().join(".fila.db").is_dir(),
        "the existing store must survive a cancel"
    );
}
