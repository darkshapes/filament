// SPDX-License-Identifier: blessing
//! Language identities backed by a tree-sitter grammar.
//!
//! `LanguageId` is the union of every grammar the workspace consumes. Callers keep their own
//! domain enums (dgrep's `Language`, grahm's `SupportedLanguage`) and map onto this type; the
//! product-specific quirks (e.g. dgrep treating `jsx` as TypeScript) live in those mapping
//! layers, not here.

use std::fmt;

/// A language that has a tree-sitter grammar compiled into `fila-syntax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LanguageId {
    Rust,
    JavaScript,
    TypeScript,
    Tsx,
    Python,
    Go,
    Java,
    C,
    Cpp,
    CSharp,
    Ruby,
    Php,
    Shell,
}

impl LanguageId {
    /// Resolve the compiled tree-sitter grammar. Single source of truth for grammar wiring.
    pub fn grammar(self) -> tree_sitter::Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
            Self::Java => tree_sitter_java::LANGUAGE.into(),
            Self::C => tree_sitter_c::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Self::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Self::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Self::Php => tree_sitter_php::LANGUAGE_PHP.into(),
            Self::Shell => tree_sitter_bash::LANGUAGE.into(),
        }
    }

    /// Canonical lowercase name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Tsx => "tsx",
            Self::Python => "python",
            Self::Go => "go",
            Self::Java => "java",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::CSharp => "c-sharp",
            Self::Ruby => "ruby",
            Self::Php => "php",
            Self::Shell => "shell",
        }
    }

    /// User-friendly display name.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Tsx => "TypeScript (TSX)",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::Java => "Java",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::CSharp => "C#",
            Self::Ruby => "Ruby",
            Self::Php => "PHP",
            Self::Shell => "Shell",
        }
    }

    /// Standard file extensions (without leading dot).
    ///
    /// `jsx` maps to `JavaScript` here; callers that treat `jsx` differently (e.g. dgrep maps
    /// it to TypeScript) keep their own mapping.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &["rs"],
            Self::JavaScript => &["js", "mjs", "cjs", "jsx"],
            Self::TypeScript => &["ts", "mts", "cts"],
            Self::Tsx => &["tsx"],
            Self::Python => &["py", "pyi"],
            Self::Go => &["go"],
            Self::Java => &["java"],
            Self::C => &["c", "h"],
            Self::Cpp => &["cpp", "cc", "cxx", "hpp", "hh", "hxx"],
            Self::CSharp => &["cs"],
            Self::Ruby => &["rb", "rake"],
            Self::Php => &["php"],
            Self::Shell => &["sh", "bash", "zsh"],
        }
    }

    /// Resolve from a file extension (case-insensitive, with or without leading dot).
    pub fn from_extension(ext: &str) -> Option<Self> {
        let clean = ext.trim_start_matches('.').to_ascii_lowercase();
        match clean.as_str() {
            "rs" => Some(Self::Rust),
            "js" | "mjs" | "cjs" | "jsx" => Some(Self::JavaScript),
            "ts" | "mts" | "cts" => Some(Self::TypeScript),
            "tsx" => Some(Self::Tsx),
            "py" | "pyi" => Some(Self::Python),
            "go" => Some(Self::Go),
            "java" => Some(Self::Java),
            "c" | "h" => Some(Self::C),
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some(Self::Cpp),
            "cs" => Some(Self::CSharp),
            "rb" | "rake" => Some(Self::Ruby),
            "php" => Some(Self::Php),
            "sh" | "bash" | "zsh" => Some(Self::Shell),
            _ => None,
        }
    }

    /// Resolve from a language name or common alias (case-insensitive, whitespace-trimmed).
    pub fn from_name(name: &str) -> Option<Self> {
        let clean = name.trim().to_ascii_lowercase();
        match clean.as_str() {
            "rust" | "rs" => Some(Self::Rust),
            "javascript" | "js" => Some(Self::JavaScript),
            "typescript" | "ts" => Some(Self::TypeScript),
            "tsx" => Some(Self::Tsx),
            "python" | "py" => Some(Self::Python),
            "go" | "golang" => Some(Self::Go),
            "java" => Some(Self::Java),
            "c" => Some(Self::C),
            "cpp" | "c++" | "cxx" => Some(Self::Cpp),
            "c-sharp" | "csharp" | "c#" | "cs" => Some(Self::CSharp),
            "ruby" | "rb" => Some(Self::Ruby),
            "php" => Some(Self::Php),
            "shell" | "bash" | "sh" | "zsh" => Some(Self::Shell),
            _ => None,
        }
    }

    /// All languages with a grammar in this crate.
    pub fn all() -> &'static [LanguageId] {
        &[
            Self::Rust,
            Self::JavaScript,
            Self::TypeScript,
            Self::Tsx,
            Self::Python,
            Self::Go,
            Self::Java,
            Self::C,
            Self::Cpp,
            Self::CSharp,
            Self::Ruby,
            Self::Php,
            Self::Shell,
        ]
    }
}

impl fmt::Display for LanguageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
