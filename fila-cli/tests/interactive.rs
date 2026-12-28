//! PTY-driven tests for the interactive `index init --force` wipe prompt and
//! the `trace --interactive` accordion.
//!
//! The prompt only appears on a TTY (see `wipe_existing_index` in main.rs);
//! the non-TTY refusal is covered in `tests/cli.rs`. These tests allocate a
//! pseudo-terminal, answer the y/N prompt, and assert the wipe outcome.
//!
//! The trace accordion test runs `trace --interactive --attached` against the
//! grahm rust fixture with a search document on stdin: hermetic, no model.

mod hermetic;

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{Read, Write};
use std::sync::Arc;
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

// ---------------------------------------------------------------------------
// trace --interactive accordion
// ---------------------------------------------------------------------------

/// The grahm rust fixture: `trace --attached` resolves seeds and traverses
/// its graph with no DB, model, or network.
fn fixture_repo() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("grahm/tests/fixtures/fixture_d_mixed")
}

/// A `fila search -f json` document whose hit lands on `process_batch`
/// (same shape `tests/attached.rs` uses; dgrep 0-based, end-exclusive).
fn trace_search_doc() -> String {
    serde_json::to_string(&serde_json::json!({
        "schema_version": fila_hash::schema::DOCUMENT_SCHEMA_VERSION,
        "query": "process_batch",
        "results": [{
            "path": "worker/src/processor.rs",
            "start_line": 1,
            "end_line": 4,
            "kind": "Function",
            "content": "pub fn process_batch() {}",
            "score": 0.9
        }],
        "timing": null
    }))
    .unwrap()
}

/// Run `fila trace --interactive --attached -p <repo>` on a PTY with `doc` on
/// stdin; send `keys` once the TUI title appears, then read until exit (bounded).
fn run_trace_tui(repo: &std::path::Path, doc: &str, keys: &[u8]) -> String {
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize {
            rows: 24,
            cols: 100,
            ..Default::default()
        })
        .expect("failed to open a pty");
    let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_fila"));
    cmd.arg("trace");
    cmd.arg("--interactive");
    cmd.arg("--attached");
    cmd.arg("-p");
    cmd.arg(repo.to_str().unwrap());
    cmd.env("FILAMENT_HOME", repo.join(".fila-home"));
    // Progress goes to stderr in verbose runs; keep the pty clean so the
    // frame assertions see only TUI output.
    cmd.env("RUST_LOG", "off");
    let mut child = pair
        .slave
        .spawn_command(cmd)
        .expect("failed to spawn fila on a pty");
    drop(pair.slave);

    // Feed the search document on stdin, then keep the writer alive: the TUI
    // reads keys through the same pty, and closing it would end the session.
    let mut writer = pair
        .master
        .take_writer()
        .expect("failed to take pty writer");
    writer
        .write_all(doc.as_bytes())
        .expect("failed to write the search document");
    // `trace --attached` reads stdin to EOF. On a pty the terminal line
    // discipline translates Ctrl-D (0x04) into EOF; without it the child
    // blocks in `read_to_end` forever and never reaches the TUI.
    writer.write_all(b"\n").expect("failed to send newline");
    // Ctrl-D on an empty line signals EOF; with a non-empty line buffer it
    // only flushes the buffer, which would leave read_to_end blocked.
    writer.write_all(&[4]).expect("failed to send EOF (Ctrl-D)");

    // The PTY reader blocks in `read`, so it runs on a worker thread feeding a
    // shared buffer; the main loop polls that buffer against a hard deadline.
    // A stalled child can never wedge the test run.
    let reader = pair
        .master
        .try_clone_reader()
        .expect("failed to clone pty reader");
    let raw = Arc::new(std::sync::Mutex::new(Vec::new()));
    let eof = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let read_err: Arc<std::sync::Mutex<Option<String>>> = Arc::new(std::sync::Mutex::new(None));
    let sink = Arc::clone(&raw);
    let eof_flag = Arc::clone(&eof);
    let err_slot = Arc::clone(&read_err);
    std::thread::spawn(move || {
        let mut reader = reader;
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    sink.lock().unwrap().extend_from_slice(&buf[..n]);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    *err_slot.lock().unwrap() = Some(e.to_string());
                    break;
                }
            }
        }
        eof_flag.store(true, std::sync::atomic::Ordering::SeqCst);
    });

    let deadline = Instant::now() + Duration::from_secs(60);
    let key_at = Instant::now() + Duration::from_secs(20);
    let mut sent = false;
    loop {
        // Send keys once the TUI title appears, or after the fallback so the
        // test still terminates when the frame never renders.
        let painted = strip_ansi(&raw.lock().unwrap());
        if !sent && (painted.contains("fila trace") || Instant::now() > key_at) {
            writer.write_all(keys).expect("failed to send keys");
            sent = true;
        }
        if let Some(e) = read_err.lock().unwrap().take() {
            let _ = child.kill();
            panic!("pty read error: {e}");
        }
        if child.try_wait().expect("wait failed").is_some() {
            break;
        }
        if eof.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            // The reader thread may still own the master; never join or wait —
            // report what was painted and let the process exit drop it.
            panic!(
                "fila did not exit within 60s; output so far:\n{}",
                strip_ansi(&raw.lock().unwrap())
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let painted = raw.lock().unwrap().clone();
    strip_ansi(&painted)
}

/// Drop CSI/OSC escape sequences so TUI frames can be matched as text.
fn strip_ansi(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek() {
                // CSI: ESC [ ... final byte in @-~
                Some('[') => {
                    chars.next();
                    for n in chars.by_ref() {
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                // OSC: ESC ] ... BEL or ESC \
                Some(']') => {
                    chars.next();
                    for n in chars.by_ref() {
                        if n == '\x07' || n == '\x1b' {
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn trace_tui_renders_and_quits() {
    // Hermetic by construction: fixture graph + attached document, no DB or
    // model. No `isolate()`: the child must see the ambient environment.
    let out = run_trace_tui(&fixture_repo(), &trace_search_doc(), b"q");
    assert!(
        out.contains("Query:"),
        "the TUI header must appear on a tty: {out}"
    );
    assert!(
        out.contains("process_batch"),
        "the seed must render in the accordion: {out}"
    );
}

#[test]
fn trace_tui_toggles_sections() {
    // Space toggles the first section, then quit.

    let out = run_trace_tui(&fixture_repo(), &trace_search_doc(), b" \x1b");
    assert!(
        out.contains("Query:"),
        "the TUI header must appear on a tty: {out}"
    );
    assert!(
        out.contains("Required by") || out.contains("Depends on"),
        "a direction section must render: {out}"
    );
}

#[test]
fn trace_tui_non_tty_prints_help_and_exits_2() {
    let _iso = hermetic::isolate();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_fila"))
        .args(["trace", "--interactive", "--attached", "-p"])
        .arg(fixture_repo())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn fila");
    {
        let mut stdin = child.stdin.take().expect("failed to take stdin");
        stdin
            .write_all(trace_search_doc().as_bytes())
            .expect("failed to write the search document");
    }
    let out = child.wait_with_output().expect("failed to wait");
    assert_eq!(out.status.code(), Some(2), "non-tty must exit 2");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("--interactive"), "help must list the flag");
}
