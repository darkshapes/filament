// SPDX-License-Identifier: blessing

//! `LanguageId`: grammar loading, extension/name resolution round trips.

use fila_syntax::LanguageId;

#[test]
fn every_language_loads_a_grammar() {
    for lang in LanguageId::all() {
        // Loading the grammar must succeed and actually parse something.
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&lang.grammar())
            .expect("grammar load failed");
        assert!(
            parser.parse("x", None).is_some(),
            "{} failed to parse",
            lang
        );
    }
}

#[test]
fn all_covers_every_variant() {
    assert_eq!(LanguageId::all().len(), 13);
}

#[test]
fn extension_resolution() {
    assert_eq!(LanguageId::from_extension("rs"), Some(LanguageId::Rust));
    assert_eq!(LanguageId::from_extension(".RS"), Some(LanguageId::Rust));
    assert_eq!(
        LanguageId::from_extension("mjs"),
        Some(LanguageId::JavaScript)
    );
    assert_eq!(
        LanguageId::from_extension("jsx"),
        Some(LanguageId::JavaScript)
    );
    assert_eq!(
        LanguageId::from_extension("mts"),
        Some(LanguageId::TypeScript)
    );
    assert_eq!(LanguageId::from_extension("tsx"), Some(LanguageId::Tsx));
    assert_eq!(LanguageId::from_extension("pyi"), Some(LanguageId::Python));
    assert_eq!(LanguageId::from_extension("hh"), Some(LanguageId::Cpp));
    assert_eq!(LanguageId::from_extension("cs"), Some(LanguageId::CSharp));
    assert_eq!(LanguageId::from_extension("rake"), Some(LanguageId::Ruby));
    assert_eq!(LanguageId::from_extension("php"), Some(LanguageId::Php));
    assert_eq!(LanguageId::from_extension("zsh"), Some(LanguageId::Shell));
    assert_eq!(LanguageId::from_extension("md"), None);
    assert_eq!(LanguageId::from_extension("json"), None);
    assert_eq!(LanguageId::from_extension(""), None);
}

#[test]
fn name_resolution() {
    assert_eq!(LanguageId::from_name("rust"), Some(LanguageId::Rust));
    assert_eq!(LanguageId::from_name("Rust"), Some(LanguageId::Rust));
    assert_eq!(LanguageId::from_name(" rs "), Some(LanguageId::Rust));
    assert_eq!(LanguageId::from_name("golang"), Some(LanguageId::Go));
    assert_eq!(LanguageId::from_name("c++"), Some(LanguageId::Cpp));
    assert_eq!(LanguageId::from_name("C#"), Some(LanguageId::CSharp));
    assert_eq!(LanguageId::from_name("csharp"), Some(LanguageId::CSharp));
    assert_eq!(LanguageId::from_name("bash"), Some(LanguageId::Shell));
    assert_eq!(LanguageId::from_name("markdown"), None);
    assert_eq!(LanguageId::from_name("kotlin"), None);
    assert_eq!(LanguageId::from_name(""), None);
}

#[test]
fn every_extension_resolves_to_its_language() {
    for lang in LanguageId::all() {
        for ext in lang.extensions() {
            assert_eq!(
                LanguageId::from_extension(ext),
                Some(*lang),
                "extension {:?} does not round-trip to {}",
                ext,
                lang
            );
        }
    }
}

#[test]
fn every_name_resolves_to_its_language() {
    for lang in LanguageId::all() {
        assert_eq!(
            LanguageId::from_name(lang.name()),
            Some(*lang),
            "canonical name {} does not round-trip",
            lang.name()
        );
    }
}

#[test]
fn display_uses_display_name() {
    assert_eq!(LanguageId::Cpp.to_string(), "C++");
    assert_eq!(LanguageId::CSharp.to_string(), "C#");
}
