//! Composition and generated-section tests for docs-gen.

mod common;

use common::{fragment, index, render_err, rendered, setup, write};

#[test]
fn include_strips_header_and_marks_provenance() {
    let tmp = setup();
    fragment(&tmp, "install", "Install steps.\n");
    index(
        &tmp,
        "[outputs.readme]\npath = \"README.md\"\ninclude = [\"install\"]\n",
    );
    let text = rendered(&tmp)["README.md"].clone();
    assert!(text.starts_with(docs_gen::HEADER));
    assert!(text.contains("<!-- ref:install -->"));
    assert!(text.contains("Install steps."));
    assert!(!text.contains("# ref:install"));
}

#[test]
fn multiple_includes_joined_with_blank_line() {
    let tmp = setup();
    fragment(&tmp, "a", "Alpha.");
    fragment(&tmp, "b", "Beta.");
    index(
        &tmp,
        "[outputs.x]\npath = \"X.md\"\ninclude = [\"a\", \"b\"]\n",
    );
    let text = rendered(&tmp)["X.md"].clone();
    assert!(text.contains("Alpha.\n\n<!-- ref:b -->\n\nBeta."));
}

#[test]
fn unknown_fragment_lists_available_ids() {
    let tmp = setup();
    fragment(&tmp, "install", "Install steps.");
    index(&tmp, "[outputs.x]\npath = \"X.md\"\ninclude = [\"nope\"]\n");
    let err = render_err(&tmp);
    assert!(err.contains("nope"), "err: {err}");
    assert!(err.contains("ref:install"), "err: {err}");
}

#[test]
fn fragment_header_must_match_stem() {
    let tmp = setup();
    write(tmp.path(), "docs-gen/ref/bad.md", "# ref:other\n\ntext\n");
    index(&tmp, "[outputs.x]\npath = \"X.md\"\ninclude = [\"bad\"]\n");
    let err = render_err(&tmp);
    assert!(err.contains("# ref:bad"), "err: {err}");
}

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
    assert!(text.contains("<!-- BEGIN GENERATED: project-name -->\nfilament\n"));
    assert!(text.contains("\nOutro.\n"), "text: {text}");
    assert!(!text.contains("stale"));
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
fn generate_only_target_created_with_header() {
    let tmp = setup();
    index(
        &tmp,
        "[outputs.s]\npath = \"docs/SMOKE.md\"\ngenerate = [\"project-name\"]\n",
    );
    let text = rendered(&tmp)["docs/SMOKE.md"].clone();
    assert!(text.starts_with(docs_gen::HEADER));
    assert!(text.contains("filament"));
}

#[test]
fn fragment_region_replaced_in_place() {
    let tmp = setup();
    fragment(&tmp, "chains", "The canonical chain.");
    let target = "README.md";
    write(
        tmp.path(),
        target,
        "Intro.\n\n<!-- BEGIN FRAGMENT: chains -->\nstale\n\
         <!-- END FRAGMENT: chains -->\n\nOutro.\n",
    );
    index(
        &tmp,
        &format!("[outputs.r]\npath = \"{target}\"\nfragment = [\"chains\"]\n"),
    );
    let text = rendered(&tmp)[target].clone();
    assert!(text.contains("Intro.\n"), "text: {text}");
    assert!(text.contains("<!-- BEGIN FRAGMENT: chains -->\n"));
    assert!(text.contains(docs_gen::HEADER));
    assert!(text.contains("The canonical chain."));
    assert!(!text.contains("stale"));
    assert!(text.contains("\nOutro.\n"), "text: {text}");
}

#[test]
fn fragment_idempotent_when_replaced_twice() {
    let tmp = setup();
    fragment(&tmp, "chains", "The canonical chain.");
    let target = "README.md";
    write(
        tmp.path(),
        target,
        "Intro.\n\n<!-- BEGIN FRAGMENT: chains -->\nstale\n\
         <!-- END FRAGMENT: chains -->\n\nOutro.\n",
    );
    index(
        &tmp,
        &format!("[outputs.r]\npath = \"{target}\"\nfragment = [\"chains\"]\n"),
    );
    let first = rendered(&tmp)[target].clone();
    write(tmp.path(), target, &first);
    let second = rendered(&tmp)[target].clone();
    assert_eq!(first, second);
}

#[test]
fn missing_fragment_markers_error() {
    let tmp = setup();
    fragment(&tmp, "chains", "The canonical chain.");
    write(tmp.path(), "README.md", "Intro.\n");
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nfragment = [\"chains\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("BEGIN FRAGMENT: chains"), "err: {err}");
}

#[test]
fn fragment_region_unknown_fragment_errors() {
    let tmp = setup();
    fragment(&tmp, "chains", "The canonical chain.");
    write(
        tmp.path(),
        "README.md",
        "<!-- BEGIN FRAGMENT: nope --><!-- END FRAGMENT: nope -->\n",
    );
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nfragment = [\"nope\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("nope"), "err: {err}");
    assert!(err.contains("ref:chains"), "err: {err}");
}

#[test]
fn fragment_target_missing_errors() {
    let tmp = setup();
    fragment(&tmp, "chains", "The canonical chain.");
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nfragment = [\"chains\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("hand-written"), "err: {err}");
}

#[test]
fn fragment_and_generate_on_same_target() {
    let tmp = setup();
    fragment(&tmp, "chains", "The canonical chain.");
    let target = "README.md";
    write(
        tmp.path(),
        target,
        "<!-- BEGIN GENERATED: project-name -->\nstale\n\
         <!-- END GENERATED: project-name -->\n\
         <!-- BEGIN FRAGMENT: chains -->\nstale\n<!-- END FRAGMENT: chains -->\n",
    );
    index(
        &tmp,
        &format!(
            "[outputs.r]\npath = \"{target}\"\n\
             generate = [\"project-name\"]\nfragment = [\"chains\"]\n"
        ),
    );
    let text = rendered(&tmp)[target].clone();
    assert!(text.contains("<!-- BEGIN GENERATED: project-name -->\nfilament\n"));
    assert!(text.contains("The canonical chain."));
    assert!(!text.contains("stale"));
}
