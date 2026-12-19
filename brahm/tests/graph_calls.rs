use brahm::graph::{EdgeKind, GraphBuilder};
use brahm::parser::{ParserRegistry, SupportedLanguage::*};
use brahm::symbols::extractor::{DefaultSymbolExtractor, SymbolExtractor};
use brahm::symbols::SymbolIndex;

fn calls(files: &[(&str, brahm::parser::SupportedLanguage, &str)]) -> Vec<String> {
    let registry = ParserRegistry::new();
    let extractor = DefaultSymbolExtractor::new();
    let mut parsed = Vec::new();
    let mut index = SymbolIndex::new();
    for &(path, language, source) in files {
        let mut file = registry.parse_source(source, language).unwrap();
        file.path = Some(path.into());
        index.extend(extractor.extract_symbols(&file));
        parsed.push(file);
    }
    let graph =
        GraphBuilder::new().build(&parsed, &index, &Default::default(), &Default::default());
    let mut calls = Vec::new();
    for caller in graph.nodes() {
        for (target, edge) in graph.outgoing_edges(&caller.id) {
            let arrow = match edge.kind {
                EdgeKind::Calls => "->",
                EdgeKind::CallsViaCallback => "~>",
                EdgeKind::CallsViaNested => "=>",
                _ => continue,
            };
            let path = target.file_path.as_ref().unwrap();
            calls.push(format!(
                "{} {arrow} {}:{}",
                caller.name,
                path.display(),
                target.name
            ));
        }
    }
    calls.sort();
    calls
}

#[test]
fn only_real_calls_link_their_enclosing_functions_once() {
    let edges = calls(&[(
        "auth.ts",
        TypeScript,
        r#"
        function validate() {}
        function clear() {}
        const login = () => { validate (); validate() }
        function logout() { clear() }
        function idle() { /* clear() */ return "validate()" }
        function outer() {
            function inner() { validate() }
            const later = () => clear()
        }
    "#,
    )]);
    assert_eq!(
        edges,
        ["login -> auth.ts:validate", "logout -> auth.ts:clear"]
    );
}

#[test]
fn prefer_local_definitions_and_skip_ambiguous_names() {
    let edges = calls(&[
        (
            "a.js",
            JavaScript,
            "const run = () => check(); function check() {}",
        ),
        ("b.js", JavaScript, "function check() {}"),
        ("c.js", JavaScript, "function ambiguous() { check() }"),
    ]);
    assert_eq!(edges, ["run -> a.js:check"]);
}

#[test]
fn rust_methods_and_qualified_calls() {
    let edges = calls(&[
        ("lib.rs", Rust, "struct Job; impl Job { fn run(&self) { self.end(); } fn end(&self) { util::save(); } }"),
        ("util.rs", Rust, "pub fn save() {}"),
    ]);
    assert_eq!(edges, ["end -> util.rs:save", "run -> lib.rs:end"]);
}

#[test]
fn direct_calls_across_grammars() {
    for (language, source) in [
        (Python, "def run():\n    check()\ndef check():\n    pass\n"),
        (
            Go,
            "package main\nfunc run() { check() }\nfunc check() {}\n",
        ),
        (
            Java,
            "class App { void run() { check(); } void check() {} }",
        ),
        (C, "void check(void) {} void run(void) { check(); }"),
        (Cpp, "void check() {} void run() { check(); }"),
        (Tsx, "function run() { check() } function check() {}"),
    ] {
        let edges = calls(&[("app", language, source)]);
        assert_eq!(edges, ["run -> app:check"], "{language}");
    }
}

#[test]
fn inline_callbacks_keep_their_owner_and_direct_calls_take_precedence() {
    let edges = calls(&[(
        "app.tsx",
        Tsx,
        r#"
        function save() {}
        function load() {}
        function draw() {}
        const App = () => {
            useEffect(() => items.map(item => draw(item)), []);
            return <button onClick={function () { save() }} onBlur={() => load()} />;
        }
        function DirectFirst() { save(); items.map(() => save()); }
        function CallbackFirst() { items.map(() => save()); save(); }
    "#,
    )]);
    assert_eq!(
        edges,
        [
            "App ~> app.tsx:draw",
            "App ~> app.tsx:load",
            "App ~> app.tsx:save",
            "CallbackFirst -> app.tsx:save",
            "DirectFirst -> app.tsx:save",
        ]
    );
}

#[test]
fn referenced_helpers_and_object_methods_keep_their_enclosing_caller() {
    let edges = calls(&[(
        "app.tsx",
        Tsx,
        r#"
        function save() {}
        function load() {}
        function draw() {}
        function App() {
            const persist = () => save();
            function submit() { persist() }
            return <button onClick={submit} />;
        }
        function store() {
            return { open() { load() }, refresh() { items.map(() => draw()) } };
        }
        function Mixed() {
            function nested() { save(); draw() }
            nested();
            save();
            items.map(() => draw());
        }
    "#,
    )]);
    assert_eq!(
        edges,
        [
            "App => app.tsx:save",
            "Mixed -> app.tsx:save",
            "Mixed ~> app.tsx:draw",
            "store => app.tsx:draw",
            "store => app.tsx:load",
        ]
    );
}

#[test]
fn generator_can_be_both_a_caller_and_a_target() {
    let edges = calls(&[(
        "jobs.ts",
        TypeScript,
        r#"
        function read() {}
        export async function* jobs() { yield read() }
        function run() { return jobs() }
    "#,
    )]);
    assert_eq!(edges, ["jobs -> jobs.ts:read", "run -> jobs.ts:jobs"]);
}

#[test]
fn helpers_respect_block_scope_and_recursive_references() {
    let edges = calls(&[(
        "app.js",
        JavaScript,
        r#"
        function used() {}
        function unused() {}
        function run() {
            first();
            function first() { second() }
            function second() { used(); first() }
            { function first() { unused() } }
            function dead() { unused() }
            function never() { dead() }
        }
    "#,
    )]);
    assert_eq!(edges, ["run => app.js:used"]);
}

#[test]
fn member_calls_still_find_class_methods() {
    let edges = calls(&[(
        "client.ts",
        TypeScript,
        "class Client { open() {} run() { this.open() } }",
    )]);
    assert_eq!(edges, ["run -> client.ts:open"]);
}

#[test]
fn callbacks_in_nested_options_belong_to_the_enclosing_caller() {
    let edges = calls(&[(
        "app.ts",
        TypeScript,
        r#"
        function validate() {}
        function equal(value: string) { return value === "" }
        function decode() { flatMap(() => attempt({ try: () => validate() })) }
        function form() { useForm({ validation: { folders: xs => xs.some(x => equal(x)) } }) }
        function idle() { const options = { try: () => validate() } }
    "#,
    )]);
    assert_eq!(edges, ["decode ~> app.ts:validate", "form ~> app.ts:equal"]);
}
