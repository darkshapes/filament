//! Stage 4 of `.plans/quiet-contract-alignment.md`: source-scan guard.
//!
//! Mirrors `dgrep/src/vectordb/store.rs::test_no_raw_println_in_production_code`,
//! but across the quiet-contract files. Production = everything before the
//! first `#[cfg(test)]` (or the whole file when no test module exists). Lines
//! tagged `// quiet-exception:` (e.g. interactive prompts that must stay raw)
//! are ignored.

/// Files whose production stdout must go through `info_print!`.
const GUARDED_FILES: [&str; 3] = [
    "src/index/mod.rs",
    "src/daemon/mod.rs",
    "src/database/mod.rs",
];

#[test]
fn no_raw_println_in_production_code() {
    let manifest_dir =
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set by cargo");
    for rel in GUARDED_FILES {
        let path = std::path::Path::new(&manifest_dir).join(rel);
        let Ok(src) = std::fs::read_to_string(&path) else {
            eprintln!("skipping {rel}: cannot read {}", path.display());
            continue;
        };
        let prod = src.find("#[cfg(test)]").map_or(src.as_str(), |i| &src[..i]);
        for (n, line) in prod.lines().enumerate() {
            if line.contains("// quiet-exception:") {
                continue;
            }
            // eprintln! and info_print! contain "println!" as a substring.
            let raw = line.replace("eprintln!", "").replace("info_print!", "");
            assert!(
                !raw.contains("println!"),
                "raw println! in {rel} line {}: {} (use info_print!)",
                n + 1,
                line.trim()
            );
        }
    }
}
