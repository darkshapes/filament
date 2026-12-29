// SPDX-License-Identifier: blessing
//! Marker-region tests for docs-gen: GENERATED markers, notes, error paths.

mod common;

use common::{index, render_err, rendered, setup, snippet, write};

#[test]
fn markers_replaced_in_place() {
    let tmp = setup();
    let target = "docs/USAGE.md";
    write(
        tmp.path(),
        target,
        "Intro.\n\n<!-- BEGIN GENERATED: project-name -->\nstale\n\
         <!-- END GENERATED: project-name -->\n\nOutro.\n",
    );
    index(
        &tmp,
        &format!("[outputs.u]\npath = \"{target}\"\ngenerate = [\"project-name\"]\n"),
    );
    let text = rendered(&tmp)[target].clone();
    assert!(text.contains("Intro.\n"), "text: {text}");
    assert!(text.contains("<!-- BEGIN GENERATED: project-name |"));
    assert!(text.contains("\nfilament\n"));
    assert!(text.contains("\nOutro.\n"), "text: {text}");
    assert!(!text.contains("stale"));
}

#[test]
fn marker_notes_normalized_on_replacement() {
    let tmp = setup();
    let target = "docs/USAGE.md";
    write(
        tmp.path(),
        target,
        "Intro.\n\n<!-- BEGIN GENERATED: project-name | hand edited note -->\nstale\n\
         <!-- END GENERATED: project-name | hand edited note -->\n\nOutro.\n",
    );
    index(
        &tmp,
        &format!("[outputs.u]\npath = \"{target}\"\ngenerate = [\"project-name\"]\n"),
    );
    let text = rendered(&tmp)[target].clone();
    assert!(!text.contains("hand edited note"), "text: {text}");
    assert!(text.contains(docs_gen::MARKER_NOTE), "text: {text}");
    assert!(text.contains("\nOutro.\n"), "text: {text}");
}

#[test]
fn missing_markers_error() {
    let tmp = setup();
    write(tmp.path(), "docs/USAGE.md", "Intro.\n");
    index(
        &tmp,
        "[outputs.u]\npath = \"docs/USAGE.md\"\ngenerate = [\"project-name\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("BEGIN GENERATED: project-name"), "err: {err}");
}

#[test]
fn unknown_fact_key_errors() {
    let tmp = setup();
    index(
        &tmp,
        "[outputs.u]\npath = \"U.md\"\ngenerate = [\"cli-flags\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("cli-flags"), "err: {err}");
}

#[test]
fn generate_only_target_created_with_blurb() {
    let tmp = setup();
    index(
        &tmp,
        "[outputs.s]\npath = \"docs/SMOKE.md\"\ngenerate = [\"project-name\"]\n",
    );
    let text = rendered(&tmp)["docs/SMOKE.md"].clone();
    assert!(text.contains("filament"));
}

#[test]
fn missing_snippet_markers_error() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    write(tmp.path(), "README.md", "Intro.\n");
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nsnippet = [\"chains\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("BEGIN GENERATED: chains"), "err: {err}");
}

#[test]
fn snippet_and_generate_on_same_target() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    let target = "README.md";
    write(
        tmp.path(),
        target,
        "<!-- BEGIN GENERATED: project-name -->\nstale\n\
         <!-- END GENERATED: project-name -->\n\
         <!-- BEGIN GENERATED: chains -->\nstale\n<!-- END GENERATED: chains -->\n",
    );
    index(
        &tmp,
        &format!(
            "[outputs.r]\npath = \"{target}\"\n\
             generate = [\"project-name\"]\nsnippet = [\"chains\"]\n"
        ),
    );
    let text = rendered(&tmp)[target].clone();
    assert!(text.contains("<!-- BEGIN GENERATED: project-name |"));
    assert!(text.contains("The canonical chain."));
    assert!(!text.contains("stale"));
}

#[test]
fn old_fragment_marker_not_recognized() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    write(
        tmp.path(),
        "README.md",
        "<!-- BEGIN FRAGMENT: chains -->\nstale\n<!-- END FRAGMENT: chains -->\n",
    );
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nsnippet = [\"chains\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("BEGIN GENERATED: chains"), "err: {err}");
}

#[test]
fn old_fragment_manifest_key_renamed_error() {
    let tmp = setup();
    snippet(&tmp, "chains", "The canonical chain.");
    write(tmp.path(), "README.md", "Intro.\n");
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nfragment = [\"chains\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("fragment"), "err: {err}");
    assert!(err.contains("snippet"), "err: {err}");
}
