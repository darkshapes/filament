// SPDX-License-Identifier: blessing
//! Caution-blurb injection tests: placement, idempotency, frontmatter.

mod common;

use common::{index, render_err, rendered, setup, snippet, write};

fn lines(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

fn count(text: &str) -> usize {
    text.matches("> [!CAUTION]").count()
}

/// Register the caution blurb and one content snippet.
fn fixtures(tmp: &tempfile::TempDir) {
    snippet(
        tmp,
        "caution",
        "> [!CAUTION]\n> Do not edit by hand.\n> Regenerate with `just docs`.",
    );
    snippet(tmp, "install", "Install steps.");
}

#[test]
fn blurb_at_line_one_without_frontmatter() {
    let tmp = setup();
    fixtures(&tmp);
    index(
        &tmp,
        "[outputs.readme]\npath = \"README.md\"\ninclude = [\"install\"]\n",
    );
    let text = rendered(&tmp)["README.md"].clone();
    let ls = lines(&text);
    assert_eq!(ls[0], "> [!CAUTION]");
    assert!(ls.contains(&"> Do not edit by hand."));
    assert!(ls.contains(&"<!-- ref:install -->"), "text: {text}");
}

#[test]
fn blurb_below_frontmatter_once() {
    let tmp = setup();
    fixtures(&tmp);
    let target = "docs/USAGE.md";
    write(
        tmp.path(),
        target,
        "---\ntitle: Usage\n---\n\n# Usage\n\n<!-- BEGIN GENERATED: project-name -->\nstale\n\
         <!-- END GENERATED: project-name -->\n",
    );
    index(
        &tmp,
        &format!("[outputs.u]\npath = \"{target}\"\ngenerate = [\"project-name\"]\n"),
    );
    let text = rendered(&tmp)[target].clone();
    assert_eq!(count(&text), 1, "text: {text}");
    let ls = lines(&text);
    assert_eq!(ls[0], "---");
    assert_eq!(ls[2], "---");
    assert_eq!(ls[3], "> [!CAUTION]");
    assert!(ls.contains(&"# Usage"));
}

#[test]
fn blurb_not_duplicated_on_re_render() {
    let tmp = setup();
    fixtures(&tmp);
    let target = "README.md";
    write(
        tmp.path(),
        target,
        "Intro.\n\n<!-- BEGIN GENERATED: project-name -->\nx\n\
         <!-- END GENERATED: project-name -->\n",
    );
    index(
        &tmp,
        &format!("[outputs.r]\npath = \"{target}\"\ngenerate = [\"project-name\"]\n"),
    );
    let first = rendered(&tmp)[target].clone();
    write(tmp.path(), target, &first);
    let second = rendered(&tmp)[target].clone();
    assert_eq!(first, second);
    assert_eq!(count(&second), 1);
}

#[test]
fn blurb_not_duplicated_on_re_render_with_frontmatter() {
    let tmp = setup();
    fixtures(&tmp);
    let target = "docs/USAGE.md";
    write(
        tmp.path(),
        target,
        "---\ntitle: Usage\n---\n\n# Usage\n\n<!-- BEGIN GENERATED: project-name -->\nx\n\
         <!-- END GENERATED: project-name -->\n",
    );
    index(
        &tmp,
        &format!("[outputs.u]\npath = \"{target}\"\ngenerate = [\"project-name\"]\n"),
    );
    let first = rendered(&tmp)[target].clone();
    write(tmp.path(), target, &first);
    let second = rendered(&tmp)[target].clone();
    assert_eq!(first, second);
    assert_eq!(count(&second), 1);
}

#[test]
fn missing_caution_snippet_errors() {
    let tmp = setup();
    std::fs::remove_file(tmp.path().join(format!("{}/caution.md", docs_gen::REF_DIR))).unwrap();
    snippet(&tmp, "install", "Install steps.");
    index(
        &tmp,
        "[outputs.readme]\npath = \"README.md\"\ninclude = [\"install\"]\n",
    );
    let err = render_err(&tmp);
    assert!(err.contains("missing 'caution'"), "err: {err}");
}

#[test]
fn old_header_banner_not_emitted() {
    let tmp = setup();
    fixtures(&tmp);
    snippet(&tmp, "chains", "The canonical chain.");
    write(
        tmp.path(),
        "README.md",
        "Intro.\n\n<!-- BEGIN GENERATED: chains -->\nstale\n\
         <!-- END GENERATED: chains -->\n",
    );
    index(
        &tmp,
        "[outputs.r]\npath = \"README.md\"\nsnippet = [\"chains\"]\n",
    );
    let text = rendered(&tmp)["README.md"].clone();
    assert!(!text.contains("GENERATED via just docs"), "text: {text}");
    assert!(!text.contains("not this file"), "text: {text}");
    assert!(text.starts_with("> [!CAUTION]"), "text: {text}");
}

/// Marker region so `generate` composition has somewhere to splice.
const MARKED: &str = "x\n\
    <!-- BEGIN GENERATED: project-name -->\nstale\n\
    <!-- END GENERATED: project-name -->\n";

/// Blurb shaped like the real `docs-gen/ref/caution.md`: leading-space lines.
fn real_shape_blurb(tmp: &tempfile::TempDir) {
    snippet(
        tmp,
        "caution",
        " <!-- CAUTION\n> Generated content. Regenerate with `just docs`.\n-->",
    );
}

#[test]
fn drifted_duplicates_collapse_to_one() {
    let tmp = setup();
    real_shape_blurb(&tmp);
    snippet(&tmp, "install", "Install steps.");
    let target = "docs/USAGE.md";
    // Three copies: one exact, one re-indented, one with a trailing blank line.
    write(
        tmp.path(),
        target,
        &format!("---\ntitle: Usage\n---\n <!-- CAUTION\n> Generated content. Regenerate with `just docs`.\n-->\n\n\
         <!-- CAUTION\n> Generated content. Regenerate with `just docs`.\n-->\n\n\
         <!-- CAUTION\n> Generated content. Regenerate with `just docs`.\n-->\n\n# Usage\n\n{MARKED}"),
    );
    index(
        &tmp,
        &format!("[outputs.u]\npath = \"{target}\"\ngenerate = [\"project-name\"]\n"),
    );
    let text = rendered(&tmp)[target].clone();
    assert_eq!(text.matches("<!-- CAUTION").count(), 1, "text: {text}");
    assert!(text.contains("# Usage"), "text: {text}");
}

#[test]
fn reindented_copy_not_duplicated() {
    let tmp = setup();
    real_shape_blurb(&tmp);
    snippet(&tmp, "install", "Install steps.");
    let target = "docs/USAGE.md";
    // On-disk copy differs only in leading whitespace on the first line.
    write(
        tmp.path(),
        target,
        &format!("---\ntitle: Usage\n---\n  <!-- CAUTION\n> Generated content. Regenerate with `just docs`.\n-->\n\n# Usage\n\n{MARKED}"),
    );
    index(
        &tmp,
        &format!("[outputs.u]\npath = \"{target}\"\ngenerate = [\"project-name\"]\n"),
    );
    let first = rendered(&tmp)[target].clone();
    assert_eq!(first.matches("<!-- CAUTION").count(), 1, "text: {first}");
    write(tmp.path(), target, &first);
    let second = rendered(&tmp)[target].clone();
    assert_eq!(first, second);
}
