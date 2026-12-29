// SPDX-License-Identifier: blessing

//! Internal tests for the `chunker` module.
//!
//! Included from `chunker/mod.rs` via `#[path]`, so tests keep access to
//! private module items (`GapTracker`, `split_if_needed`, chunker fields).

use crate::chunker::extractor::{
    get_extractor, BashExtractor, CSharpExtractor, CppExtractor, GoExtractor, JavaExtractor,
    LanguageExtractor, PhpExtractor, PythonExtractor, RubyExtractor, RustExtractor,
};
use crate::chunker::parser::{extract_node_name, is_definition_node, CodeParser};
use crate::chunker::semantic::{GapTracker, SemanticChunker};
use crate::chunker::{window_stride, Chunk, ChunkKind, Chunker, DEFAULT_CONTEXT_LINES};
use crate::file::Language;
use std::path::Path;

#[test]
fn test_semantic_chunker_creation() {
    let chunker = SemanticChunker::new(100, 2000, 10);
    assert_eq!(chunker.max_chunk_lines, 100);
    assert_eq!(chunker.max_chunk_chars, 2000);
    assert_eq!(chunker.overlap_lines, 10);
}

#[test]
fn test_chunk_semantic_rejects_source_over_cap() {
    let mut chunker = SemanticChunker::new(100, 2000, 10).with_max_file_size(10);
    let err = chunker
        .chunk_semantic(Language::Rust, Path::new("t.rs"), "fn main() { long }")
        .unwrap_err();
    assert!(
        format!("{err:#}").contains("file too large"),
        "expected a file-too-large error, got: {err:#}"
    );
}

#[test]
fn test_chunk_semantic_accepts_source_under_cap() {
    let mut chunker = SemanticChunker::new(100, 2000, 10).with_max_file_size(1024);
    let chunks = chunker
        .chunk_semantic(Language::Rust, Path::new("t.rs"), "fn main() {}")
        .unwrap();
    assert!(!chunks.is_empty());
}

#[test]
fn test_overlap_exceeds_max_chunk_lines_fallback() {
    let mut chunker = SemanticChunker::new(5, 100, 10);
    let content = (0..20)
        .map(|i| format!("line {}", i))
        .collect::<Vec<_>>()
        .join("\n");

    let chunks = chunker
        .chunk_semantic(Language::Unknown, Path::new("notes.txt"), &content)
        .expect("overlap > max_chunk_lines must not fail");

    assert!(!chunks.is_empty());
}

#[test]
fn test_chunk_rust_code() {
    let mut chunker = SemanticChunker::new(100, 2000, 10);

    let rust_code = r#"
/// This is a doc comment
fn hello_world() {
    println!("Hello, 世界!");
}

fn add(a: i32, b: i32) -> i32 {
    a + b
}

struct Point {
    x: f64,
    y: f64,
}
"#;

    let path = Path::new("test.rs");
    let chunks = chunker
        .chunk_semantic(Language::Rust, path, rust_code)
        .unwrap();

    // Should have at least 3 definition chunks (2 functions + 1 struct)
    assert!(
        chunks.len() >= 3,
        "Expected at least 3 chunks, got {}",
        chunks.len()
    );

    // Check that we have function chunks
    let function_chunks: Vec<_> = chunks
        .iter()
        .filter(|c| c.kind == ChunkKind::Function)
        .collect();
    assert!(
        function_chunks.len() >= 2,
        "Expected at least 2 function chunks"
    );

    // Check that first function has signature
    let hello_chunk = function_chunks
        .iter()
        .find(|c| c.content.contains("hello_world"));
    assert!(hello_chunk.is_some(), "Should find hello_world function");

    if let Some(chunk) = hello_chunk {
        assert!(chunk.signature.is_some(), "Should have signature");
        assert!(chunk.signature.as_ref().unwrap().contains("fn hello_world"));
    }
}

#[test]
fn test_chunk_python_code() {
    let mut chunker = SemanticChunker::new(100, 2000, 10);

    let python_code = r#"
def hello():
    """Say hello"""
    print("Hello!")

class Calculator:
    """A simple calculator"""

    def add(self, a, b):
        """Add two numbers"""
        return a + b
"#;

    let path = Path::new("test.py");
    let chunks = chunker
        .chunk_semantic(Language::Python, path, python_code)
        .unwrap();

    // Should have at least 2 chunks (function + class)
    assert!(chunks.len() >= 2, "Expected at least 2 chunks");

    // Check for docstrings
    let chunks_with_docs: Vec<_> = chunks.iter().filter(|c| c.docstring.is_some()).collect();
    assert!(
        !chunks_with_docs.is_empty(),
        "Should have chunks with docstrings"
    );
}

#[test]
fn test_chunk_unsupported_language() {
    let mut chunker = SemanticChunker::new(100, 2000, 10);

    let content = "Some random text file\nWith multiple lines\nThat should be chunked\nAs fallback";
    let path = Path::new("test.txt");

    let chunks = chunker
        .chunk_semantic(Language::Unknown, path, content)
        .unwrap();

    // Should use fallback chunking
    assert!(!chunks.is_empty());
    assert!(chunks.iter().all(|c| c.kind == ChunkKind::Block));
}

#[test]
fn test_gap_tracking() {
    let content = "line 0\nline 1\nline 2\nline 3\nline 4";
    let mut tracker = GapTracker::new(content);

    // Mark lines 1-2 as covered: end is exclusive, [1, 3)
    tracker.mark_covered(1, 3);

    // Should have gaps: [0], [3-4]
    let path = Path::new("test.txt");
    let gaps = tracker.extract_gaps(path);

    assert_eq!(gaps.len(), 2, "Should have 2 gaps");
    assert_eq!(gaps[0].start_line, 0);
    assert_eq!(gaps[0].end_line, 1);
    assert_eq!(gaps[1].start_line, 3);
    assert_eq!(gaps[1].end_line, 5);
}

#[test]
fn test_gap_end_line_is_exclusive() {
    let content = "a\nb\nc\nd";
    let mut tracker = GapTracker::new(content);

    // Cover only line 1: [start=1, end=2)
    tracker.mark_covered(1, 2);

    let gaps = tracker.extract_gaps(Path::new("test.txt"));
    assert_eq!(gaps.len(), 2, "Expected gaps [0,1) and [2,4)");
    assert_eq!((gaps[0].start_line, gaps[0].end_line), (0, 1));
    assert_eq!((gaps[1].start_line, gaps[1].end_line), (2, 4));
    assert_eq!(gaps[1].content, "c\nd");
}

#[test]
fn test_gap_out_of_range_end_is_ignored() {
    let content = "a\nb";
    let mut tracker = GapTracker::new(content);

    // end_line beyond the file must not panic or underflow
    tracker.mark_covered(0, usize::MAX);
    assert!(tracker.extract_gaps(Path::new("test.txt")).is_empty());
}

#[test]
fn test_definition_end_does_not_cover_next_line() {
    let mut chunker = SemanticChunker::new(100, 2000, 10);
    // fn spans rows 0..3; row 3 is an uncovered statement that must
    // still appear in gap output.
    let src = "fn a() {\n    let x = 1;\n}\ncall_a();\nfn b() {\n    let y = 2;\n}\n";

    let chunks = chunker
        .chunk_semantic(Language::Rust, Path::new("t.rs"), src)
        .unwrap();

    let gap = chunks
        .iter()
        .find(|c| c.content.trim() == "call_a();")
        .expect("uncovered line after definition must remain a gap chunk");
    assert_eq!(gap.kind, ChunkKind::Block);
    assert_eq!(gap.start_line, 3);
}

#[test]
fn test_definition_at_eof_without_trailing_newline() {
    let mut chunker = SemanticChunker::new(100, 2000, 10);
    // Definition's last line is the file's last line; no trailing newline.
    let src = "use foo;\n\nfn a() {\n    let x = 1;\n}";

    let chunks = chunker
        .chunk_semantic(Language::Rust, Path::new("t.rs"), src)
        .unwrap();

    let fn_chunk = chunks
        .iter()
        .find(|c| c.kind == ChunkKind::Function)
        .expect("function chunk");
    assert_eq!(fn_chunk.start_line, 2);
    assert_eq!(fn_chunk.end_line, 5);

    // Lines before the definition still produce a gap.
    assert!(
        chunks
            .iter()
            .any(|c| c.kind == ChunkKind::Block && c.content.contains("use foo;")),
        "leading gap must be preserved"
    );
}

#[test]
fn test_chunk_splitting() {
    let chunker = SemanticChunker::new(5, 100, 1); // Very small limit

    let large_content = (0..20)
        .map(|i| format!("line {}", i))
        .collect::<Vec<_>>()
        .join("\n");
    let chunk = Chunk::new(
        large_content,
        0,
        20,
        ChunkKind::Function,
        "test.rs".to_string(),
    );

    let splits = chunker.split_if_needed(chunk);

    // Should be split into multiple chunks
    assert!(splits.len() > 1, "Should split large chunk");

    // All splits should be marked as incomplete
    for split in &splits {
        assert!(
            !split.is_complete,
            "Split chunks should be marked incomplete"
        );
        assert!(
            split.split_index.is_some(),
            "Split chunks should have index"
        );
    }
}

#[test]
fn test_context_breadcrumbs() {
    let mut chunker = SemanticChunker::new(100, 2000, 10);

    let rust_code = r#"
impl MyStruct {
    fn method(&self) {
        println!("method");
    }
}
"#;

    let path = Path::new("test.rs");
    let chunks = chunker
        .chunk_semantic(Language::Rust, path, rust_code)
        .unwrap();

    // Find method chunk
    let method_chunk = chunks.iter().find(|c| c.kind == ChunkKind::Method);

    if let Some(chunk) = method_chunk {
        // Should have context: File > Impl > Method
        assert!(chunk.context.len() >= 2, "Should have nested context");
        assert!(chunk.context[0].contains("File:"));
    }
}

#[test]
fn test_chunk_file_trait_preserves_context_lines() {
    let mut lines: Vec<String> = ["fn first() {", "    let x = 1;", "}", ""]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for i in 0..10 {
        lines.push(format!("let filler_{} = {};", i, i));
    }
    lines.extend(
        ["fn second() {", "    let y = 2;", "}"]
            .into_iter()
            .map(String::from),
    );
    let content = lines.join("\n");
    let path = Path::new("t.rs");

    let chunker = SemanticChunker::new(100, 2000, 10).with_context_lines(7);
    let chunks = chunker.chunk_file(path, &content).expect("chunk_file");
    let second = chunks
        .iter()
        .find(|c| c.content.contains("fn second"))
        .expect("second function chunk");
    let prev = second.context_prev.as_deref().expect("context_prev");
    assert_eq!(
        prev.lines().count(),
        7,
        "context_lines(7) must survive the Chunker trait path, got:\n{}",
        prev
    );

    // Default config (3 context lines) must differ, proving the 7 above
    // is not the default leaking through.
    let default_chunks = SemanticChunker::new(100, 2000, 10)
        .chunk_file(path, &content)
        .expect("chunk_file");
    let default_second = default_chunks
        .iter()
        .find(|c| c.content.contains("fn second"))
        .expect("second function chunk");
    let default_prev = default_second
        .context_prev
        .as_deref()
        .expect("context_prev");
    assert_eq!(default_prev.lines().count(), DEFAULT_CONTEXT_LINES);
}

#[test]
fn test_split_zero_overlap_tiles_span_exactly() {
    // 20-line chunk at rows [100, 120), max=5, overlap=0.
    let chunker = SemanticChunker::new(5, usize::MAX, 0);
    let content = (0..20)
        .map(|i| format!("line {}", i))
        .collect::<Vec<_>>()
        .join("\n");
    let chunk = Chunk::new(content, 100, 120, ChunkKind::Function, "t.rs".to_string());

    let splits = chunker.split_if_needed(chunk);

    let expected = [(100, 105), (105, 110), (110, 115), (115, 120)];
    assert_eq!(splits.len(), expected.len());
    for (split, &(start, end)) in splits.iter().zip(expected.iter()) {
        assert_eq!(split.start_line, start, "part start_line");
        assert_eq!(split.end_line, end, "part end_line");
    }
    // First/last split preserve the original span.
    assert_eq!(splits.first().unwrap().start_line, 100);
    assert_eq!(splits.last().unwrap().end_line, 120);
}

#[test]
fn test_split_parts_never_exceed_chunk_end() {
    // Regression: when the chunk claims fewer rows than its content has
    // lines, the old loop tiled the content and emitted parts starting at
    // or past chunk.end_line, with end_line beyond it as well.
    // Span = 10 rows, content = 20 lines, overlap=4 -> stride 1.
    let chunker = SemanticChunker::new(5, usize::MAX, 4);
    let content = (0..20)
        .map(|i| format!("line {}", i))
        .collect::<Vec<_>>()
        .join("\n");
    let chunk = Chunk::new(content, 100, 110, ChunkKind::Function, "t.rs".to_string());

    let splits = chunker.split_if_needed(chunk);

    assert_eq!(splits.first().unwrap().start_line, 100);
    assert_eq!(splits.last().unwrap().end_line, 110);
    for split in &splits {
        assert!(
            split.end_line <= 110,
            "part [{}..{}] escapes chunk span",
            split.start_line,
            split.end_line
        );
        assert!(
            split.start_line < split.end_line,
            "degenerate part [{}..{})",
            split.start_line,
            split.end_line
        );
        assert!(
            !split.content.trim().is_empty(),
            "part [{}..{}) has empty content",
            split.start_line,
            split.end_line
        );
    }
}

#[test]
fn test_split_with_overlap_shares_region_and_ends_at_chunk_end() {
    // max=5, overlap=1 -> stride 4. Consecutive parts share one line and
    // the final part clamps to the chunk end.
    let chunker = SemanticChunker::new(5, usize::MAX, 1);
    let content = (0..20)
        .map(|i| format!("line {}", i))
        .collect::<Vec<_>>()
        .join("\n");
    let chunk = Chunk::new(content, 100, 120, ChunkKind::Function, "t.rs".to_string());

    let splits = chunker.split_if_needed(chunk);

    assert_eq!(splits.len(), 5);
    assert_eq!(splits.first().unwrap().start_line, 100);
    assert_eq!(splits.last().unwrap().end_line, 120);
    // Overlap: each part starts 4 rows after the previous one.
    for w in splits.windows(2) {
        assert_eq!(w[1].start_line - w[0].start_line, 4, "stride mismatch");
    }
    // Content of part k+1 begins with the overlap line of part k.
    for w in splits.windows(2) {
        let prev_last = w[0].content.lines().last().unwrap();
        // Skip the "// [Part n/m]" header line of the next part.
        let next_first = w[1].content.lines().nth(1).unwrap();
        assert_eq!(prev_last, next_first, "overlap region not shared");
    }
}

#[test]
fn test_parse_rust_code() {
    let parser = CodeParser::new();
    let source = r#"
fn main() {
    println!("Hello, 世界!");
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
    print("Hello, 世界!")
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
    console.log("Hello, 世界!");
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

#[test]
fn test_get_extractor() {
    assert!(get_extractor(Language::Rust).is_some());
    assert!(get_extractor(Language::Python).is_some());
    assert!(get_extractor(Language::JavaScript).is_some());
    assert!(get_extractor(Language::TypeScript).is_some());
    assert!(get_extractor(Language::CSharp).is_some());
    assert!(get_extractor(Language::Go).is_some());
    assert!(get_extractor(Language::Java).is_some());
    assert!(get_extractor(Language::C).is_some());
    assert!(get_extractor(Language::Cpp).is_some());
    assert!(get_extractor(Language::Ruby).is_some());
    assert!(get_extractor(Language::Php).is_some());
    assert!(get_extractor(Language::Shell).is_some());
    assert!(get_extractor(Language::Markdown).is_none());
}

#[test]
fn test_rust_definition_types() {
    let extractor = RustExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"function_item"));
    assert!(types.contains(&"struct_item"));
    assert!(types.contains(&"enum_item"));
    assert!(types.contains(&"impl_item"));
}

#[test]
fn test_python_definition_types() {
    let extractor = PythonExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"function_definition"));
    assert!(types.contains(&"class_definition"));
}

#[test]
fn test_go_definition_types() {
    let extractor = GoExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"function_declaration"));
    assert!(types.contains(&"method_declaration"));
}

#[test]
fn test_java_definition_types() {
    let extractor = JavaExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"method_declaration"));
    assert!(types.contains(&"class_declaration"));
}

#[test]
fn test_csharp_definition_types() {
    let extractor = CSharpExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"method_declaration"));
    assert!(types.contains(&"class_declaration"));
    assert!(types.contains(&"interface_declaration"));
    assert!(types.contains(&"namespace_declaration"));
}

#[test]
fn test_cpp_definition_types() {
    let extractor = CppExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"function_definition"));
    assert!(types.contains(&"class_specifier"));
    assert!(types.contains(&"struct_specifier"));
}

#[test]
fn test_ruby_definition_types() {
    let extractor = RubyExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"method"));
    assert!(types.contains(&"class"));
    assert!(types.contains(&"module"));
}

#[test]
fn test_php_definition_types() {
    let extractor = PhpExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"function_definition"));
    assert!(types.contains(&"class_declaration"));
    assert!(types.contains(&"trait_declaration"));
}

#[test]
fn test_bash_definition_types() {
    let extractor = BashExtractor;
    let types = extractor.definition_types();

    assert!(types.contains(&"function_definition"));
}

#[test]
fn test_chunker() {
    // TODO: Add tests
}

#[test]
fn test_window_stride() {
    assert_eq!(window_stride(10, 3), 7);
    assert_eq!(window_stride(10, 10), 1);
    assert_eq!(window_stride(5, 100), 1);
    assert_eq!(window_stride(0, 0), 1);
}

#[test]
fn test_extract_string_literals() {
    let code = r#"
            let x = "hello";
            let y = 'world';
            let headers = [("API-VERSION", "2")];
            let msg = `template string`;
        "#;

    let literals = Chunk::extract_string_literals(code);

    assert!(literals.contains(&"hello".to_string()));
    assert!(literals.contains(&"world".to_string()));
    assert!(literals.contains(&"API-VERSION".to_string()));
    assert!(literals.contains(&"2".to_string()));
    assert!(literals.contains(&"template string".to_string()));

    assert_eq!(literals.len(), 5);
}

#[test]
fn test_extract_string_literals_with_escapes() {
    let code = "let msg = \"Hello \\\"World\\\"!\";";

    let literals = Chunk::extract_string_literals(code);

    assert_eq!(literals.len(), 1);
    assert_eq!(literals[0], "Hello \"World\"!");
}
