// SPDX-License-Identifier: blessing
//! gen-docs CLI: regenerate, regenerate facts, or check docs outputs.
//! See .plans/docs-dedup.md.

use docs_gen::cli;
use docs_gen::{render_all, render_generated, GENERATED_FACTS};

fn run(argv: &[String]) -> i32 {
    let args = match cli::parse_args(argv) {
        Ok(a) => a,
        Err(_) => {
            eprintln!("usage: gen-docs [--check | --facts] [--root <path>]");
            return 2;
        }
    };
    if args.facts {
        return facts_mode(&args.root);
    }
    let rendered = match render_all(&args.root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if args.check {
        let drift = cli::drift(&args.root, &rendered);
        if !drift.is_empty() {
            for rel in &drift {
                println!("drift: {rel}");
            }
            println!(
                "{} file(s) differ from generated output; run 'just docs'",
                drift.len()
            );
            return 1;
        }
        println!("docs: {} output(s) up to date", rendered.len());
        0
    } else {
        match cli::write_all(&args.root, &rendered) {
            Ok(written) => {
                println!("docs: wrote {written} output(s)");
                0
            }
            Err(e) => {
                eprintln!("error: {e}");
                1
            }
        }
    }
}

/// `--facts`: run the extractors and rewrite docs-gen/gen/generated.toml.
fn facts_mode(root: &std::path::Path) -> i32 {
    let facts = match docs_gen::facts_gen::generate_all(root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let text = render_generated(&facts);
    let path = root.join(GENERATED_FACTS);
    if let Err(e) = std::fs::write(&path, text) {
        eprintln!("error: {}: {e}", path.display());
        return 1;
    }
    println!(
        "facts: wrote {} generated fact(s) to {GENERATED_FACTS}",
        facts.len()
    );
    0
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&argv));
}
