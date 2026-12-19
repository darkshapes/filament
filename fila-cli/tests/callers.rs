mod hermetic;

use std::process::Command;

fn callers(repo: &std::path::Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_fila"))
        .arg("callers")
        .args(args)
        .arg("--path")
        .arg(repo)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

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

    let run = |args: &[&str]| callers(repo.path(), args);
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

#[test]
fn callbacks_include_imported_functions_but_skip_unrelated_names() {
    let _iso = hermetic::isolate();
    let repo = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| callers(repo.path(), args);
    std::fs::write(
        repo.path().join("app.tsx"),
        "export function save() {}\nfunction App() { return <button onClick={() => save()} /> }",
    )
    .unwrap();
    let callback: serde_json::Value =
        serde_json::from_str(&run(&["save", "--format", "json"])).unwrap();
    assert_eq!(
        callback["definitions"][0]["callers"][0]["relation"],
        "called_by_via_callback"
    );
    assert!(run(&["save"]).contains("app.tsx:2 App (via callback)"));

    std::fs::write(
        repo.path().join("actions.ts"),
        "export function review() {}",
    )
    .unwrap();
    std::fs::write(
        repo.path().join("panel.tsx"),
        r#"import { useState } from "react";
           import { save } from "./app";
           function Panel() {
               const [open, review] = useState(false);
               return <button onClick={() => { review(!open); save(); }} />;
           }"#,
    )
    .unwrap();
    assert!(run(&["review"]).contains("(no callers found)"));
    assert!(run(&["save"]).contains("Panel (via callback)"));
}

#[test]
fn nested_callers_have_a_distinct_relation_and_label() {
    let _iso = hermetic::isolate();
    let repo = tempfile::tempdir().unwrap();
    std::fs::write(
        repo.path().join("app.js"),
        "function target() {}\nfunction outer() { function inner() { target() } inner() }",
    )
    .unwrap();
    let result = callers(repo.path(), &["target", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(
        doc["definitions"][0]["callers"][0]["relation"],
        "called_by_via_nested"
    );
    assert!(callers(repo.path(), &["target"]).contains("outer (via nested function)"));
}

#[test]
fn member_calls_need_an_imported_namespace_to_match_a_free_function() {
    let _iso = hermetic::isolate();
    let repo = tempfile::tempdir().unwrap();
    std::fs::write(repo.path().join("api.ts"), "export function serve() {}").unwrap();
    std::fs::write(repo.path().join("other.ts"), "export const port = 3000").unwrap();
    std::fs::write(
        repo.path().join("app.ts"),
        r#"import * as api from "./api";
           import * as other from "./other";
           import { serve } from "./api";
           function direct() { serve() }
           function qualified() { api.serve() }
           function unrelated(server: Server) { server.serve() }
           function differentModule() { other.serve() }"#,
    )
    .unwrap();
    let out = callers(repo.path(), &["serve", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
    let names: Vec<_> = doc["definitions"][0]["callers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["direct", "qualified"]);
}
