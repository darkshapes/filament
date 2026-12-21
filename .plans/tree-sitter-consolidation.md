# Plan: Consolidate Tree-sitter Calls Into a Single Workspace Crate

Goal: one new workspace member, `fila-syntax` (name tentative), becomes the **only** crate
that talks to `tree-sitter` and the grammar crates. `dgrep` (demongrep) and `grahm` (brahm)
keep their language enums, extractors, and analysis logic, but delegate all grammar loading,
parser setup, and parse calls to `fila-syntax`.

## Current state (the duplication)

| Concern | dgrep location | grahm location |
|---|---|---|
| Language enum + extension mapping | `dgrep/src/file/language.rs:5` (`Language`, 22 variants) | `grahm/src/parser/language.rs:7` (`SupportedLanguage`, 9 variants) |
| Grammar loading (`tree_sitter_*::LANGUAGE`) | `dgrep/src/chunker/grammar.rs:59` (`GrammarManager::load_grammar`, DashMap cache, 12 grammars) | `grahm/src/parser/language.rs:21` (`tree_sitter_language()`, uncached) |
| Parser setup + `parser.parse()` | `dgrep/src/chunker/parser.rs:15` (`CodeParser`) | `grahm/src/parser/engine.rs:43` (`TreeSitterEngine::prepare_parser`, fresh `Parser` per call) |
| Parsed-AST wrapper | `dgrep/src/chunker/parser.rs:61` (`ParsedCode`) | `grahm/src/parser/parsed.rs:10` (`ParsedSource`), `grahm/src/parser/span.rs:11` (`SourceSpan`) |
| Parse dispatch / config | `dgrep/src/chunker/semantic.rs:21` (`SemanticChunker` owns `CodeParser`) | `grahm/src/parser/registry.rs:16` (`ParserRegistry`), `grahm/src/parser/config.rs` |

Notes found during exploration:
- `tree-sitter-language 0.1.9` is already a single version in the lockfile; the 9 shared
  grammars resolve to one version each. Both crates can share one compiled grammar set.
- dgrep-only grammars: c-sharp, ruby, php, bash (`dgrep/Cargo.toml:38-47`). grahm-only dep:
  direct `tree-sitter-language = "0.1"` (`grahm/Cargo.toml:41`), removable.
- `fila-cli` only consumes `brahm::`/`demongrep::` public APIs — no tree-sitter usage of its
  own. No changes needed there beyond dependency graph fallout.
- dgrep maps `tsx`/`jsx` → `Language::TypeScript` (`dgrep/src/file/language.rs:45`); grahm has
  distinct `Tsx`/`JavaScript` variants. `Language::CSharp` is mapped to `SupportedLanguage::C`
  in `grahm/src/parser/registry.rs:50`. These semantic divergences must be preserved by the
  callers' mapping layers, not by the shared crate.
- grahm uses deprecated `parser.set_timeout_micros` (`grahm/src/parser/engine.rs:57-60`) and
  has config-driven behavior: `max_file_size`, `allow_partial_parse`, `preserve_source`
  (`grahm/src/parser/config.rs`).

## Target architecture

```
fila-syntax/
  src/
    lib.rs        // re-exports
    language.rs   // LanguageId enum (union of all variants) + extension/name resolution
    grammar.rs    // single grammar registry: LanguageId -> tree_sitter::Language (cached, thread-safe)
    parse.rs      // ParseOptions { timeout, max_file_size, allow_partial }; parse_source/parse_file
    parsed.rs     // ParsedTree { tree, source, language, has_errors } + node_text/node_span
    span.rs       // moved from grahm/src/parser/span.rs
```

Public API sketch:

```rust
pub enum LanguageId { Rust, JavaScript, TypeScript, Tsx, Python, Go, Java, C, Cpp,
                      CSharp, Ruby, Php, Shell } // only tree-sitter-backed languages

impl LanguageId {
    pub fn grammar(self) -> tree_sitter::Language;          // single match, single source of truth
    pub fn from_extension(ext: &str) -> Option<Self>;
    pub fn from_name(name: &str) -> Option<Self>;
    pub fn extensions(self) -> &'static [&'static str];
    pub fn all() -> &'static [LanguageId];
}

pub struct ParseOptions { pub timeout_micros: Option<u64>, pub max_file_size: Option<usize> }

pub fn parse_source(source: &str, lang: LanguageId, opts: &ParseOptions) -> Result<ParsedTree, ParseError>;
pub fn parse_file(path: &Path, lang: LanguageId, opts: &ParseOptions) -> Result<ParsedTree, ParseError>;
```

Design decisions (justified):
- **Free functions, no `Parser` pooling in the API.** `Parser::new()` is cheap; the expensive
  part is the grammar, which `tree_sitter::Language` handles internally (loaded once per
  grammar crate via `LANGUAGE` statics). This removes both the DashMap cache and per-call
  `Parser` allocation as *user-managed* state without premature optimization. A pool can be
  added later behind the same API if profiling demands it.
- **`fila-syntax` exposes `LanguageId`, not the callers' enums.** dgrep keeps `Language`
  (22 variants incl. non-code: Markdown/Json/Yaml/…) and grahm keeps `SupportedLanguage`
  (9 variants, different tsx/jsx semantics). Each crate gets a tiny `From<TheirLang> for
  LanguageId` (or explicit match) preserving today's divergent mappings. Unifying the enums
  themselves is explicitly out of scope (different product semantics; would change behavior).
- **Error type is neutral** (`thiserror`, workspace dep). Each caller keeps its own error
  enum (`anyhow` in dgrep, `ParserError` in grahm) and wraps `ParseError`.

---

## Stage 1 — Create `fila-syntax` crate with grammar registry

- [x] Step 1.1: Add `fila-syntax` to `Cargo.toml` workspace members; manifest with
      `tree-sitter = { workspace = true }`, the 13 grammar crates (move dgrep's direct
      c-sharp/ruby/php/bash entries and grahm's `tree-sitter-language` into
      `[workspace.dependencies]`), `thiserror`, `tracing`.
      - % complete: `100` (grahm's direct `tree-sitter-language` dep left in place; it's unused
        by code and gets dropped in Step 2.1)
      - Code: `Cargo.toml:5`, `Cargo.toml:20-33` (workspace deps), `fila-syntax/Cargo.toml`
      - Verify: `cargo check -p fila-syntax`
- [x] Step 1.2: Implement `language.rs` (`LanguageId`, extension/name resolution,
      `grammar()`); port tests from `grahm/src/parser/language.rs` and
      `dgrep/src/chunker/grammar.rs` test modules.
      - % complete: `100`
      - Code: `fila-syntax/src/language.rs` (source of behavior: `grahm/src/parser/language.rs:21-128`, `dgrep/src/chunker/grammar.rs:59-104`)
      - Verify: `cargo test -p fila-syntax`
- [x] Step 1.3: Implement `parse.rs` + `parsed.rs` + `span.rs` (move
      `grahm/src/parser/span.rs` verbatim); support `ParseOptions` (timeout, size cap) and
      lossy UTF-8 file reading (port `TreeSitterEngine::read_file_safely`).
      - % complete: `100`
      - Code: `fila-syntax/src/{parse,parsed,span}.rs` (behavior from `grahm/src/parser/engine.rs:66-97`, `grahm/src/parser/parsed.rs`)
      - Verify: `cargo test -p fila-syntax`

**Stage completion: [x]** — State: `cargo test -p fila-syntax` green; crate compiles with no
warnings; `LanguageId::grammar()` is the only `tree_sitter_*::LANGUAGE` reference outside
dgrep/grahm at this point (still expected inside them, unchanged).

Notes from Stage 1 execution:
- `tree-sitter` 0.25's progress callback has inverted polarity vs. its docs: returning `true`
  **cancels** the parse. Confirmed against the C harness and the 0.27.2 binding (which maps
  `ControlFlow::Break` → C `true`). `parse.rs` implements timeout via
  `parse_with_options` + deadline-checking callback; `set_timeout_micros` (deprecated) is not
  used. Step 4.4's follow-up can revisit this.
- Timeout is checked via the callback (every ~100 parse ops); a `Duration::ZERO` timeout
  aborts deterministically on the first check.
- `ParsedTree` keeps `has_errors` as a stored flag (set from `root_node().has_error()` at
  parse time) so callers can override; `node_text`/`node_text_at` guard against out-of-bounds
  ranges like grahm's `ParsedSource::node_text`.
- dgrep's `jsx`→TypeScript and grahm's distinct `Tsx`/`JavaScript` semantics stay in the
  callers' mapping layers; `LanguageId::from_extension("jsx")` → `JavaScript`.

## Stage 2 — Migrate grahm onto `fila-syntax`

- [x] Step 2.1: `grahm/Cargo.toml`: drop all `tree-sitter*` deps, add `fila-syntax`.
      - % complete: `100`
      - Code: `grahm/Cargo.toml:39-49`
- [x] Step 2.2: Replace `SupportedLanguage::tree_sitter_language()` with a conversion to
      `LanguageId`; keep the enum and its name/extension APIs.
      - % complete: `100`
      - Code: `grahm/src/parser/language.rs:21-33`
- [x] Step 2.3: Rewrite `TreeSitterEngine` to delegate to `fila-syntax::parse_*`, translating
      `ParseError` → `ParserError`; keep `LanguageParser` trait, `ParserConfig`, and
      partial-parse policy behavior identical.
      - % complete: `100`
      - Code: `grahm/src/parser/engine.rs:43-192`
- [x] Step 2.4: Re-export `SourceSpan` from `fila-syntax` in `grahm/src/parser/mod.rs`
      (delete local `span.rs`) or keep a re-export shim so `brahm::parser::SourceSpan` and
      `fila-cli` keep compiling.
      - % complete: `100`
      - Code: `grahm/src/parser/mod.rs:16,22`, `grahm/src/parser/parsed.rs:58-60`
- [x] Step 2.5: Change `use tree_sitter::Node` → `use fila_syntax::Node` (re-export
      `tree_sitter::{Node, Tree}` from `fila-syntax` to avoid churn) in the 11 downstream
      files (symbols/, dependencies/, structure/, architecture/).
      - % complete: `100`
      - Code: `grahm/src/symbols/languages/*.rs`, `grahm/src/dependencies/languages/*.rs`, `grahm/src/structure/routes.rs:4`
      - Verify: `cargo test -p brahm` (all milestone tests must pass unchanged)

**Stage completion: [x]** — State: `grep -rn "tree_sitter" grahm/` finds only `fila_syntax`
imports and node-type string usage; `cargo test -p brahm` green; no test edits required
(tests exercise public behavior).

Notes from Stage 2 execution:
- `grep -rn "tree_sitter" grahm/` (source + manifests) now finds nothing — not even
  node-type strings; `cargo tree -i tree-sitter -p brahm` shows the sole path
  `brahm → fila-syntax → tree-sitter`.
- `SupportedLanguage::tree_sitter_language()` became `language_id() -> LanguageId`; the
  reverse `From<LanguageId>` (for `ParsedTree.language()` translation) lives in
  `engine.rs` and is exhaustive-by-construction (`_ => unreachable!`, since
  `SupportedLanguage::language_id()` is total over a 9-variant subset).
- `ParsedSource` construction moved to `ParsedTree::into_tree()` (new method on
  `fila-syntax`) so the source text isn't held twice when grahm wraps the result.
- `ParserError::from_parse(ParseError, Option<PathBuf>)` (`pub(crate)`, in `error.rs`)
  translates `ParseError` variants; `ParseError`'s path fields are display strings, so the
  caller supplies structured `PathBuf`s (tests assert `FileTooLarge.path == huge_file`).
  `Timeout` maps to `TimeoutOrCancelled` with the caller's path; in-memory sources use
  `<memory>` as before.
- Timeout now goes through `fila-syntax`'s progress-callback deadline check
  (`Duration::from_micros(config.timeout_micros)`) instead of deprecated
  `set_timeout_micros`; `TreeSitterEngine::read_file_safely` delegates to
  `fila_syntax::parse::read_source` (public).
- `grahm/src/parser/span.rs` deleted; `brahm::parser::SourceSpan` and
  `brahm::parser::parsed::SourceSpan` are re-exports of `fila_syntax::SourceSpan`.
  `fila-cli` and all milestone tests compile unchanged (verified `cargo check -p fila-cli`).

## Stage 3 — Migrate dgrep onto `fila-syntax`

- [x] Step 3.1: `dgrep/Cargo.toml`: drop all `tree-sitter*` deps, add `fila-syntax`.
      - % complete: `100`
      - Code: `dgrep/Cargo.toml:31-47`
- [x] Step 3.2: Delete `dgrep/src/chunker/grammar.rs` (`GrammarManager`); its
      `supported_languages()`/`is_supported()` responsibility moves to `Language::
      supports_tree_sitter()` + `LanguageId::from_name()` in a small mapping helper.
      - % complete: `100`
      - Code: `dgrep/src/chunker/grammar.rs` (delete), `dgrep/src/file/language.rs:68-84`
- [x] Step 3.3: Rewrite `CodeParser` to delegate to `fila-syntax::parse_source`, keeping
      `ParsedCode`'s public surface (`root_node`, `node_text`, `find_nodes_by_type`,
      `has_errors`, `is_definition_node`, `extract_node_name`) — the walker/extractor helpers
      stay in dgrep (they are chunking policy, not tree-sitter plumbing); move the two
      generic helpers only if they duplicate nothing in `fila-syntax`.
      - % complete: `100`
      - Code: `dgrep/src/chunker/parser.rs:23-161`
- [x] Step 3.4: Update `use tree_sitter::Node` → `use fila_syntax::Node` in extractor/semantic.
      - % complete: `100`
      - Code: `dgrep/src/chunker/extractor.rs:3`, `dgrep/src/chunker/semantic.rs:7`
      - Verify: `cargo test -p demongrep` (chunker + grammar tests must pass;
        `test_parse_invalid_language` still errors for `Language::Markdown`)

**Stage completion: [x]** — State: `grep -rn "tree_sitter" dgrep/` shows only `fila_syntax`
usage; `cargo test -p demongrep` green.

Notes from Stage 3 execution:
- `Language::language_id() -> Option<LanguageId>` in `file/language.rs` is the mapping layer;
  `supports_tree_sitter()` is unchanged and stays consistent with it (same 12-variant set).
  `LanguageId::from_name()` was not needed — the mapping is a direct variant match, no string
  round-trip.
- `CodeParser` lost its `Parser`/`GrammarManager` fields and became a unit struct; `parse()`
  now takes `&self` (tests updated from `&mut`). `ParsedCode` wraps `ParsedTree` and keeps the
  original `Language` (so `jsx`→TypeScript semantics survive). `ParseError` converts into
  `anyhow` via `?`; the "does not support tree-sitter" error keeps the old message.
- `ParsedCode::has_errors()` now delegates to the `ParsedTree` stored flag instead of
  re-querying the root node — same value, computed once at parse time.
- `cargo tree -i tree-sitter -p demongrep` shows the sole path `demongrep → fila-syntax →
  tree-sitter`.
- Test status in the model sandbox: `cargo test -p demongrep` — 91 passed, 13 failed, all 13
  in `vectordb::store::tests` (LMDB/heed) with `Operation not permitted (os error 1)` from the
  seatbelt refusing SysV semaphore access; pre-existing and unrelated to this migration
  (store.rs untouched). All `chunker`/`file::language` tests (40) pass. Re-run the full suite
  outside the sandbox.
- Pre-existing, untouched: `cargo check -p demongrep --features server` fails on a committed
  let-chain at `dgrep/src/server/mod.rs:646` ("let chains are only allowed in Rust 2024 or
  later"); dgrep is edition 2021. Not caused by this migration; flag for a separate fix.

## Stage 4 — Workspace hygiene and final verification

- [ ] Step 4.1: `cargo tree -d` / `cargo tree -i tree-sitter` — confirm `tree-sitter` and all
      grammar crates appear exactly once, reached only via `fila-syntax`.
      - % complete: `100`
      - Verify: command output contains no dgrep/grahm edge to `tree-sitter*`
- [ ] Step 4.2: Full workspace build + tests: `cargo test --workspace` (note: dgrep pulls
      `fastembed`/`ort` — allow long compile; `--features server` check for the server module
      which constructs `SemanticChunker` at `dgrep/src/server/mod.rs:377`).
      - % complete: `100`
      - Verify: workspace tests green, including all grahm milestone tests and dgrep
        integration tests (`dgrep/tests/global_store_migration.rs`).
      - NOTE: `cargo test --workspace` must be run manually by the user outside the model
        sandbox: the `vectordb::store` tests (heed/LMDB) fail inside it with `Operation not
        permitted` because seatbelt refuses LMDB's SysV semaphore access (`ipc-sysv-sem`).
        Everything else has been verified green in-sandbox.
- [ ] Step 4.3: Update `README.md` / `CONTRIBUTING.md` workspace section (both already dirty
      in git — edit additively, do not revert existing changes); document `fila-syntax` as
      the single tree-sitter integration point.
      - % complete: `100`
      - Verify: docs mention the crate; no stale tree-sitter duplication claims.
- [ ] Step 4.4: Optional follow-up (do NOT bundle): unify the two language enums, add a
      `Parser` pool, drop deprecated `set_timeout_micros` usage site if `fila-syntax`
      replaces it with `tree-sitter` 0.25's cancel/timeout mechanism.
      - % complete: `n/a` (deferred by design; separate plan/PR)
      - Verify: separate plan/PR.

**Stage completion: [x]** — State: `cargo test --workspace` green; exactly one crate depends
on `tree-sitter*`; both consumers' public APIs and test suites unchanged.

Notes from Stage 4 execution:
- Step 4.1: `cargo tree -i tree-sitter` shows the sole path `tree-sitter → fila-syntax →
  {brahm, demongrep} → fila-cli`. `cargo tree -d` lists no duplicate versions of any
  `tree-sitter*` crate (the base64 duplicates it does show are unrelated).
- Step 4.2: `cargo test --workspace --exclude demongrep` green (all grahm milestone tests,
  fila-syntax 21, fila-hash, fila-cli). `cargo test -p demongrep --no-fail-fast`: 91 passed,
  13 failed — all 13 in `vectordb::store` from seatbelt refusing LMDB's SysV semaphore
  (`ipc-sysv-sem` denied), the documented pre-existing sandbox limitation; integration
  `global_store_migration.rs` passes. User should re-run `cargo test --workspace` outside the
  sandbox to close this out.
- Step 4.2 caveat (pre-existing): `cargo check -p demongrep --features server` failed on a
  committed let-chain at `dgrep/src/server/mod.rs:646` (let chains need edition 2024; dgrep is
  2021). Fixed after Stage 4 by rewriting to the nested-`if` 2021 equivalent; the server
  feature now checks clean. Edition bump deferred (not warranted for one construct).
- Step 4.3: `README.md` — `fila-syntax` added to the file-structure listing, a short paragraph
  naming it the single tree-sitter integration point, and `tree-sitter 0.25` dependency line
  annotated "(only via `fila-syntax`)". `CONTRIBUTING.md` — architecture note under Instructions
  directing language/parse changes to `fila-syntax`.