// SPDX-License-Identifier: blessing

//! Internal tests for the `facts_gen` module (env-vars fact).
//!
//! Included from `facts_gen/mod.rs` via `#[path]`, so tests keep access to
//! the module's items through plain `use crate::facts_gen::...` paths.

use crate::facts_gen::env_vars::{render_table, scan_text, EnvVar};

#[test]
fn finds_var_and_var_os_reads_only() {
    let text = "let a = std::env::var(\"A_VAR\").ok();\n\
                let b = std::env::var_os(\"B_VAR\");\n\
                unsafe { std::env::set_var(\"C_VAR\", \"1\") };\n";
    let mut out = Vec::new();
    scan_text(text, "x", &mut out);
    let names: Vec<&str> = out.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["A_VAR", "B_VAR"]);
}

#[test]
fn skips_cfg_test_blocks() {
    let text = "let a = std::env::var(\"REAL_VAR\");\n\
                #[cfg(test)]\n\
                mod tests {\n\
                    #[test]\n\
                    fn t() {\n\
                        std::env::set_var(\"TEST_ONLY\", \"1\");\n\
                        let _ = std::env::var(\"TEST_ONLY\");\n\
                    }\n\
                }\n";
    let mut out = Vec::new();
    scan_text(text, "x", &mut out);
    let names: Vec<&str> = out.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["REAL_VAR"]);
}

#[test]
fn ignores_dynamic_names_and_macros() {
    let text = "let a = std::env::var(key);\nlet b = env!(\"CARGO_PKG_VERSION\");\n";
    let mut out = Vec::new();
    scan_text(text, "x", &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn attaches_nearest_doc_comment() {
    let text = "    /// State root override.\n    let v = std::env::var_os(\"FILAMENT_HOME\");\n\
                let w = std::env::var(\"OTHER\");\n";
    let mut out = Vec::new();
    scan_text(text, "x", &mut out);
    assert_eq!(out[0].purpose, "State root override.");
    // The purpose persists until a later doc comment replaces it.
    assert_eq!(out[1].purpose, "State root override.");
}

#[test]
fn table_escapes_pipes() {
    let vars = vec![EnvVar {
        name: "A".into(),
        crate_name: "c".into(),
        purpose: "does | things".into(),
    }];
    assert!(render_table(&vars).contains("| `A` | c | does \\| things |"));
}
