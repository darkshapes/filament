use crate::file::Language;
use anyhow::{anyhow, Result};
use fila_syntax::{parse_source, Node, ParseOptions, ParsedTree};

/// Default maximum source size accepted for parsing (2 MB), matching
/// `grahm::parser::config::DEFAULT_MAX_PARSE_FILE_SIZE`.
pub const DEFAULT_MAX_FILE_SIZE: usize = 2 * 1024 * 1024;

/// Parses source code into ASTs via the shared `fila-syntax` grammar registry.
///
/// A `Parser` is created per call inside `fila-syntax`; this type exists only to keep the
/// chunker's call sites unchanged.
#[derive(Clone)]
pub struct CodeParser {
    max_file_size: usize,
}

impl CodeParser {
    /// Create a new code parser with the default size cap.
    pub fn new() -> Self {
        Self::with_max_file_size(DEFAULT_MAX_FILE_SIZE)
    }

    /// Create a code parser rejecting sources larger than `max_file_size` bytes.
    pub fn with_max_file_size(max_file_size: usize) -> Self {
        Self { max_file_size }
    }

    /// Parse source code for a given language
    pub fn parse(&self, language: Language, source: &str) -> Result<ParsedCode> {
        let language_id = language
            .language_id()
            .ok_or_else(|| anyhow!("Language {} does not support tree-sitter", language.name()))?;

        let options = ParseOptions::new().with_max_file_size(self.max_file_size);
        let parsed = parse_source(source, language_id, &options)?;
        Ok(ParsedCode { parsed, language })
    }
}

impl Default for CodeParser {
    fn default() -> Self {
        Self::new()
    }
}

/// Represents parsed code with its AST
pub struct ParsedCode {
    parsed: ParsedTree,
    language: Language,
}

impl ParsedCode {
    /// Get the root node of the parse tree
    pub fn root_node(&self) -> Node<'_> {
        self.parsed.root_node()
    }

    /// Get the source code
    pub fn source(&self) -> &str {
        self.parsed.source()
    }

    /// Get the language
    pub fn language(&self) -> Language {
        self.language
    }

    /// Get text for a node
    pub fn node_text(&self, node: Node) -> Result<&str> {
        node.utf8_text(self.source().as_bytes())
            .map_err(|e| anyhow!("Failed to get node text: {}", e))
    }

    /// Check if the parse has any errors
    pub fn has_errors(&self) -> bool {
        self.parsed.has_errors()
    }

    /// Walk the tree and find all nodes of a given type
    ///
    /// Note: This returns node IDs that can be used to access nodes via the tree
    pub fn find_nodes_by_type(&self, node_type: &str) -> Vec<(usize, usize)> {
        let mut node_positions = Vec::new();
        self.walk_tree(self.root_node(), &mut |node| {
            if node.kind() == node_type {
                // Store byte range instead of node reference
                node_positions.push((node.start_byte(), node.end_byte()));
            }
        });
        node_positions
    }

    /// Walk the entire tree, calling a function for each node
    fn walk_tree<F>(&self, node: Node, callback: &mut F)
    where
        F: FnMut(Node),
    {
        callback(node);

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.walk_tree(child, callback);
        }
    }
}

/// Helper to check if a node is a definition (function, class, etc.)
pub fn is_definition_node(node: Node) -> bool {
    matches!(
        node.kind(),
        "function_declaration"
            | "function_definition"
            | "function_item"
            | "method_definition"
            | "class_declaration"
            | "class_definition"
            | "struct_item"
            | "enum_item"
            | "impl_item"
            | "trait_item"
            | "type_item"
    )
}

/// Extract the name from a definition node
pub fn extract_node_name<'a>(node: Node, source: &'a [u8]) -> Option<&'a str> {
    // Try to get name from field
    if let Some(name_node) = node.child_by_field_name("name") {
        return name_node.utf8_text(source).ok();
    }

    // Fall back to searching for identifier children
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if matches!(
            child.kind(),
            "identifier" | "type_identifier" | "field_identifier" | "property_identifier"
        ) {
            if let Ok(text) = child.utf8_text(source) {
                return Some(text);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_rust_code() {
        let parser = CodeParser::new();
        let source = r#"
fn main() {
    println!("Hello, world!");
}
        "#;

        let result = parser.parse(Language::Rust, source);
        assert!(result.is_ok());

        let parsed = result.unwrap();
        assert_eq!(parsed.language(), Language::Rust);
        assert!(!parsed.has_errors());
    }

    #[test]
    fn test_parse_python_code() {
        let parser = CodeParser::new();
        let source = r#"
def hello():
    print("Hello, world!")
        "#;

        let result = parser.parse(Language::Python, source);
        assert!(result.is_ok());

        let parsed = result.unwrap();
        assert_eq!(parsed.language(), Language::Python);
        assert!(!parsed.has_errors());
    }

    #[test]
    fn test_parse_javascript_code() {
        let parser = CodeParser::new();
        let source = r#"
function hello() {
    console.log("Hello, world!");
}
        "#;

        let result = parser.parse(Language::JavaScript, source);
        assert!(result.is_ok());

        let parsed = result.unwrap();
        assert_eq!(parsed.language(), Language::JavaScript);
        assert!(!parsed.has_errors());
    }

    #[test]
    fn test_find_function_nodes_rust() {
        let parser = CodeParser::new();
        let source = r#"
fn foo() {}
fn bar() {}
fn baz() {}
        "#;

        let parsed = parser.parse(Language::Rust, source).unwrap();
        let function_positions = parsed.find_nodes_by_type("function_item");

        assert_eq!(function_positions.len(), 3);
    }

    #[test]
    fn test_is_definition_node() {
        let parser = CodeParser::new();
        let source = "fn test() {}";

        let parsed = parser.parse(Language::Rust, source).unwrap();
        let root = parsed.root_node();

        let mut found_def = false;
        let mut cursor = root.walk();
        for child in root.children(&mut cursor) {
            if is_definition_node(child) {
                found_def = true;
            }
        }

        assert!(found_def);
    }

    #[test]
    fn test_extract_node_name_rust() {
        let parser = CodeParser::new();
        let source = "fn hello_world() {}";

        let parsed = parser.parse(Language::Rust, source).unwrap();
        let root = parsed.root_node();

        // Find function node manually
        let mut cursor = root.walk();
        let mut func_node = None;
        for child in root.children(&mut cursor) {
            if child.kind() == "function_item" {
                func_node = Some(child);
                break;
            }
        }

        assert!(func_node.is_some());
        let name = extract_node_name(func_node.unwrap(), source.as_bytes());
        assert_eq!(name, Some("hello_world"));
    }

    #[test]
    fn test_parse_invalid_language() {
        let parser = CodeParser::new();
        let source = "some code";

        let result = parser.parse(Language::Markdown, source);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_with_syntax_error() {
        let parser = CodeParser::new();
        let source = "fn incomplete("; // Syntax error

        let result = parser.parse(Language::Rust, source);
        assert!(result.is_ok()); // Parser succeeds even with errors

        let parsed = result.unwrap();
        assert!(parsed.has_errors()); // But marks the tree as having errors
    }

    #[test]
    fn test_parse_rejects_source_over_cap() {
        let parser = CodeParser::with_max_file_size(10);
        let err = match parser.parse(Language::Rust, "this source is far too long") {
            Ok(_) => panic!("oversized source must be rejected"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("file too large"),
            "expected a file-too-large error, got: {err:#}"
        );
    }

    #[test]
    fn test_parse_accepts_source_under_cap() {
        let parser = CodeParser::with_max_file_size(1024);
        let parsed = parser.parse(Language::Rust, "fn main() {}").unwrap();
        assert!(!parsed.has_errors());
    }
}
