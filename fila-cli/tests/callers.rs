mod hermetic;

use std::process::Command;

#[test]
fn callers_needs_no_index_and_distinguishes_missing_from_unused() {
    let _iso = hermetic::isolate();
    let repo = tempfile::tempdir().unwrap();
    std::fs::write(
        repo.path().join("a.ts"),
        "function check() {}\nfunction login() { check() }",
    )
    .unwrap();
    std::fs::write(repo.path().join("b.ts"), "function check() {}").unwrap();

    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_fila"))
            .arg("callers")
            .args(args)
            .arg("--path")
            .arg(repo.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };

    let json = run(&["check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
    let defs = doc["definitions"].as_array().unwrap();
    assert_eq!(defs.len(), 2);
    assert_eq!(defs[0]["path"], "a.ts");
    assert_eq!(defs[0]["callers"][0]["name"], "login");
    assert_eq!(defs[0]["callers"][0]["line"], 2);
    assert_eq!(defs[1]["path"], "b.ts");
    assert!(defs[1]["callers"].as_array().unwrap().is_empty());
    assert!(run(&["check"]).contains("a.ts:2 login"));
    assert!(run(&["missing"]).contains("No function or method"));
}
