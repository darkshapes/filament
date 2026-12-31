// SPDX-License-Identifier: blessing
//! `languages` fact: the grammar registry (`fila_syntax::LanguageId`) plus
//! dgrep's grammar-less line-based languages, rendered as Markdown tables.
//! dgrep/grahm map onto the registry; this fact is the single source of truth
//! for "which languages the workspace supports and how".

use dgrep::file::Language;
use fila_syntax::LanguageId;
use grahm::parser::SupportedLanguage;

/// Render the `languages` fact body: grammar table plus line-based table.
pub fn render() -> String {
    let mut out = String::from("AST aware\n\n");
    out.push_str(&render_grammar_table(LanguageId::all()));
    out.push_str("\n\nLine-based search indexes without a grammar\n\n");
    out.push_str(&render_line_table(&line_based()));
    out
}

/// Markdown table of grammars: display name, extensions, dgrep/grahm support.
pub fn render_grammar_table(langs: &[LanguageId]) -> String {
    let mut out = String::from(
        "| Language | Extensions | vector | graph |\n| -------- | ---------- | ----- | ----- |\n",
    );
    for lang in langs {
        let exts = dotted(lang.extensions());
        // dgrep folds jsx/tsx into TypeScript, so match on extensions, not names.
        let dgrep_ok = Language::from_extension(lang.extensions()[0])
            .language_id()
            .is_some();
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            lang.display_name(),
            exts,
            yes_no(dgrep_ok),
            yes_no(SupportedLanguage::from_language_name(lang.name()).is_some())
        ));
    }
    out.trim_end().to_string()
}

/// dgrep languages that are indexable but have no compiled grammar.
pub fn line_based() -> Vec<(&'static str, &'static [&'static str])> {
    let mut out = Vec::new();
    for lang in all_dgrep_languages() {
        if lang.language_id().is_none() && lang.is_indexable() {
            out.push((lang.name(), extensions_of(lang)));
        }
    }
    out
}

/// Markdown table of line-based languages.
pub fn render_line_table(rows: &[(&'static str, &'static [&'static str])]) -> String {
    let mut out = String::from("| Language | Extensions |\n| -------- | ---------- |\n");
    for (name, exts) in rows {
        out.push_str(&format!("| {name} | {} |\n", dotted(exts)));
    }
    out.trim_end().to_string()
}

/// Every variant of dgrep's `Language` enum, in declaration order.
fn all_dgrep_languages() -> Vec<Language> {
    use Language::*;
    vec![
        Rust, Python, JavaScript, TypeScript, Go, Java, C, Cpp, CSharp, Ruby, Php, Swift, Kotlin,
        Shell, Markdown, Json, Yaml, Toml, Sql, Html, Css,
    ]
}

/// dgrep extensions for one grammar-less language. The sets mirror
/// `Language::from_extension`; the drift test pins them against that mapping.
fn extensions_of(lang: Language) -> &'static [&'static str] {
    match lang {
        Language::Swift => &["swift"],
        Language::Kotlin => &["kt", "kts"],
        Language::Markdown => &["md", "markdown", "txt"],
        Language::Json => &["json"],
        Language::Yaml => &["yaml", "yml"],
        Language::Toml => &["toml"],
        Language::Sql => &["sql"],
        Language::Html => &["html", "htm"],
        Language::Css => &["css", "scss", "sass", "less"],
        _ => &[],
    }
}

/// Backtick-dot joined extension list.
fn dotted(exts: &[&'static str]) -> String {
    exts.iter()
        .map(|e| format!("`.{e}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}
