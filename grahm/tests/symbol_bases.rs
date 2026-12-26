//! Stage 1 of trace-edge-kinds: Symbol.bases extraction per language.

use grahm::parser::{ParserRegistry, SupportedLanguage};
use grahm::symbols::extractor::{DefaultSymbolExtractor, SymbolExtractor};
use grahm::symbols::types::Symbol;

fn extract_bases(source: &str, lang: SupportedLanguage) -> Vec<Symbol> {
    let registry = ParserRegistry::new();
    let parsed = registry.parse_source(source, lang).expect("parse");
    DefaultSymbolExtractor::new().extract_symbols(&parsed)
}

fn find<'a>(symbols: &'a [Symbol], name: &str) -> &'a Symbol {
    symbols
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("symbol {} not found", name))
}

#[test]
fn test_python_simple_base() {
    let syms = extract_bases("class A(Base):\n    pass\n", SupportedLanguage::Python);
    assert_eq!(find(&syms, "A").bases, vec!["Base".to_string()]);
}

#[test]
fn test_python_dotted_and_multiple_bases() {
    let syms = extract_bases(
        "class B(Base, mixin.Helper):\n    pass\n",
        SupportedLanguage::Python,
    );
    assert_eq!(find(&syms, "B").bases, vec!["Base", "Helper"]);
}

#[test]
fn test_python_no_bases() {
    let syms = extract_bases("class C:\n    pass\n", SupportedLanguage::Python);
    assert!(find(&syms, "C").bases.is_empty());
}

#[test]
fn test_python_generic_and_metaclass_skipped() {
    let syms = extract_bases(
        "class D(Generic[T], metaclass=ABCMeta):\n    pass\n",
        SupportedLanguage::Python,
    );
    assert_eq!(find(&syms, "D").bases, vec!["Generic".to_string()]);
}

#[test]
fn test_java_superclass_and_interfaces() {
    let src = "public class A extends B implements C, D {}\n";
    let syms = extract_bases(src, SupportedLanguage::Java);
    let bases = find(&syms, "A").bases.clone();
    for expected in ["B", "C", "D"] {
        assert!(
            bases.contains(&expected.to_string()),
            "expected base {} in {:?}",
            expected,
            bases
        );
    }
}

#[test]
fn test_java_interface_extends() {
    let syms = extract_bases(
        "public interface I extends J, K {}\n",
        SupportedLanguage::Java,
    );
    let bases = find(&syms, "I").bases.clone();
    for expected in ["J", "K"] {
        assert!(
            bases.contains(&expected.to_string()),
            "expected base {} in {:?}",
            expected,
            bases
        );
    }
}

#[test]
fn test_java_generic_superclass_strips_type_args() {
    let syms = extract_bases("class A extends Foo<Bar> {}\n", SupportedLanguage::Java);
    assert_eq!(find(&syms, "A").bases, vec!["Foo".to_string()]);
}

#[test]
fn test_java_no_bases() {
    let syms = extract_bases("class A {}\n", SupportedLanguage::Java);
    assert!(find(&syms, "A").bases.is_empty());
}

#[test]
fn test_ts_extends_and_implements() {
    let src = "class A extends B implements C {}\n";
    let syms = extract_bases(src, SupportedLanguage::TypeScript);
    assert_eq!(find(&syms, "A").bases, vec!["B", "C"]);
}

#[test]
fn test_js_extends() {
    let syms = extract_bases("class A extends Base {}\n", SupportedLanguage::JavaScript);
    assert_eq!(find(&syms, "A").bases, vec!["Base".to_string()]);
}

#[test]
fn test_js_no_heritage() {
    let syms = extract_bases("class A {}\n", SupportedLanguage::JavaScript);
    assert!(find(&syms, "A").bases.is_empty());
}

#[test]
fn test_ts_interface_extends() {
    let syms = extract_bases(
        "interface A extends B, C.D {}\n",
        SupportedLanguage::TypeScript,
    );
    assert_eq!(find(&syms, "A").bases, vec!["B", "D"]);
}
