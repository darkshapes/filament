// SPDX-License-Identifier: blessing
//! Composition and snippet tests for docs-gen.

mod common;

use common::{index, render_err, rendered, setup, snippet, write};

#[test]
fn include_marks_provenance() {
    let tmp = setup();
    snippet(&tmp, "install", "Install steps.\n");
    index(
        &tmp,
        "[outputs.readme]\npath = \"README.md\"\ninclude = [\"install\"]\n",
    );
    let text = rendered(&tmp)["README.md"].clone();
    assert!(text.contains("<!-- ref:install -->"));
    assert!(text.contains("Install steps."));
    assert!(!text.contains("# ref:install"));
}

#[test]
fn multiple_includes_joined_with_blank_line() {
    let tmp = setup();
    snippet(&tmp, "a", "Alpha.");
    snippet(&tmp, "b", "Beta.");
    index(
        &tmp,
        "[outputs.x]\npath = \"X.md\"\ninclude = [\"a\", \"b\"]\n",
    );
    let text = rendered(&tmp)["X.md"].clone();
    assert!(text.contains("Alpha.\n\n<!-- ref:b -->\n\nBeta."));
}

#[test]
fn unknown_snippet_lists_available_ids() {
    let tmp = setup();
    snippet(&tmp, "install", "Install steps.");
    index(&tmp, "[outputs.x]\npath = \"X.md\"\ninclude = [\"nope\"]\n");
    let err = render_err(&tmp);
    assert!(err.contains("nope"), "err: {err}");
    assert!(err.contains("ref:install"), "err: {err}");
}

#[test]
fn snippet_header_must_match_stem() {
    let tmp = setup();
    write(tmp.path(), "docs-gen/ref/bad.md", "# ref:other\n\ntext\n");
    index(&tmp, "[outputs.x]\npath = \"X.md\"\ninclude = [\"bad\"]\n");
    let err = render_err(&tmp);
    assert!(err.contains("# ref:bad"), "err: {err}");
}

#[test]
fn snippet_region_replaced_in_place() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    let target = "README.md";
    write(
        tmp.path(),
        target,
        "Intro.\n\n<!-- BEGIN GENERATED: chains -->\nstale\n\
         <!-- END GENERATED: chains -->\n\nOutro.\n",
    );
    index(
        &tmp,
        &format!("[outputs.r]\npath = \"{target}\"\nsnippet = [\"chains\"]\n"),
    );
    let text = rendered(&tmp)[target].clone();
    assert!(text.contains("Intro.\n"), "text: {text}");
    assert!(text.contains("<!-- BEGIN GENERATED: chains |"));
    assert!(text.contains("The canonical chain."));
    assert!(!text.contains("stale"));
    assert!(text.contains("\nOutro.\n"), "text: {text}");
}

#[test]
fn snippet_idempotent_when_replaced_twice() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    let target = "README.md";
    write(
        tmp.path(),
        target,
        "Intro.\n\n<!-- BEGIN GENERATED: chains -->\nstale\n\
         <!-- END GENERATED: chains -->\n\nOutro.\n",
    );
    index(
        &tmp,
        &format!("[outputs.r]\npath = \"{target}\"\nsnippet = [\"chains\"]\n"),
    );
    let first = rendered(&tmp)[target].clone();
    write(tmp.path(), target, &first);
    let second = rendered(&tmp)[target].clone();
    assert_eq!(first, second);
}

#[test]
fn snippet_region_unknown_snippet_errors() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    write(
        tmp.path(),
        "README.md",
        "<!-- BEGIN GENERATED: nope --><!-- END GENERATED: nope -->\n",
    );
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nsnippet = [\"nope\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("nope"), "err: {err}");
    assert!(err.contains("ref:chains"), "err: {err}");
}

#[test]
fn snippet_target_missing_errors() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nsnippet = [\"chains\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("hand-written"), "err: {err}");
}
