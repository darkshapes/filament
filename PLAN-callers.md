# Plan: implement the `callers` feature (from `callers-changed.md`) into the current tree

`callers-changed.md` is a mangled diff dump (comment banners, interleaved old/new lines,
broken identifiers like `call*pattern`). Treat it as a *specification of intent*, not a
patch: reconstruct each hunk against the current files. This plan orders the work by
dependency and flags where the new code diverges from current project patterns.

The feature, end to end: replace the current substring-based call heuristic in
`GraphBuilder` with a real AST-based call-edge builder (with `calls`, `calls_via_callback`,
`calls_via_nested` edge kinds), expose a new `fila callers <name>` command that works
**without** the ML index, and make `--format json` stdout strictly one document by routing
dgrep's `println!` progress through `info_print!` + a quiet flag.

---

## 0. Cross-cutting notes (read first)

### API drift: the diff was written against a newer brahm than this tree

| Diff assumes | Current tree has | Action |
| --- | --- | --- |
| `ParsedSource::file_path()` used as the accessor | `parsed.path: Option<PathBuf>` field (`brahm/src/parser/parsed.rs`); `file_path()` *does* exist as a wrapper (line 71) — both work | Either is fine; prefer `parsed.path.as_deref()` for clarity, or keep `file_path()` to stay close to the diff |
| `symbol_index.get_by_file(path)` returns `Option` (`if let Some(...)`) | `brahm/src/symbols/index.rs:111` returns `Vec<&Symbol>` | Drop the `.as_ref().into_iter().unwrap_or(false)` acrobatics; iterate the Vec directly |
| `graph.nodes()` yields owned/`&GraphNode` with `caller.name`, `target.file_path` | `engine.rs:100` yields `&GraphNode` — compatible | none |
| `blast_radius` rewritten around `dependents_with_depth` | current `blast_radius` (engine.rs:203) is the pre-refactor version the diff replaces | apply the refactor as-is; it's behavior-compatible (see §2.2 caveat) |

### Pattern differences (new code vs. current project)

1. **AST walking vs. substring matching.** Current builder step 6 does
   `parsed.source.contains(&format!("{name}("))` — no AST at all. The new code walks the
   tree-sitter CST with an explicit `stack` of `(Node, Option<owner>)` pairs, per-language
   `NodeKind` string literals (`"call_expression"`, `"method_invocation"`, `"function_item"`…).
   This is the single biggest stylistic break; the rest of brahm's builder only touches
   typed analysis results, never raw nodes. It is nevertheless the right direction (the old
   heuristic produces false positives from strings/comments and misses cross-file calls
   entirely).
2. **Grammar-string coupling.** The new code hardcodes tree-sitter node kinds for 8 grammars
   inline. Current brahm centralizes per-language quirks in `symbols/languages/*` and
   `dependencies/languages/*`. Acceptable short-term; note it as debt (a future
   `graph/call_kinds.rs` per language would match project layout).
3. **`#[derive(Default)] struct LocalHelpers`** and friends are free functions + one small
   struct at module bottom — consistent with the existing `normalize_file_id` helper, so
   this fits the file's conventions.
4. **Edge precedence as policy.** The `calls.entry(...).or_insert(kind)` +
   "direct beats nested beats callback" logic is new graph *semantics* encoded in the
   builder; today `GraphEdge::new(EdgeKind::Calls)` is added blindly. Downstream
   (`call_neighbors`, `call_label`) depends on exactly one edge per (caller, callee) pair.
5. **Relation strings move from call-site to edge-kind-derived.** Current `call_neighbors`
   takes `relation: &'static str` from the caller (`"calls"`/`"called_by"`). The new code
   derives the relation from `(edge.kind, incoming)` — a 6-arm match producing
   `called_by_via_callback` etc. Update the `Neighbor::relation` doc comment accordingly.
6. **`trace` gains a `path` field on `SearchRequest`.** Current `unify::trace` builds
   `SearchRequest { query, max_results, model, ..Default }` with no `path`; the diff sets
   `path: Some(repo.to_path_buf())`. This changes search scoping for trace — verify the
   fixture-based trace tests still pass (they may have been passing by luck before).

---

## Stage 1 — brahm: types and symbol/dependency extraction (no behavior change yet)

### 1.1 `brahm/src/graph/types.rs` (+6)
- Add `EdgeKind::CallsViaCallback` and `EdgeKind::CallsViaNested` after `Calls`.
- Add `Display` arms: `calls_via_callback`, `calls_via_nested`.
- Check `EdgeKind` is not `#[derive(Serialize, Deserialize)]`-pinned by stored reports:
  graph JSON export (`graph/export.rs`, contract tests) only serializes kinds dynamically;
  adding variants is safe. `milestone05_stage02_graph.rs` doesn't match on exhaustiveness —
  verify with `cargo check -p brahm --tests` (any exhaustive `match` will fail loudly).

### 1.2 `brahm/src/symbols/languages/javascript.rs` (+1/-1)
- Widen the arm at line ~46: `"function_declaration"` →
  `"function_declaration" | "generator_function_declaration"`.
- `extract_function` needs no change: it reads the `name` field, which generator
  declarations also carry.

### 1.3 `brahm/src/dependencies/languages/javascript.rs` (+5/-1)
- Current code (line ~85) uses `clause_child.child_by_field_name("alias")` for
  `namespace_import`, which is **not a real field** in the tree-sitter javascript grammar —
  `import * as api from "…"` parses alias as a plain `identifier` child, so the current
  code always takes the `else` branch and pushes the bare `"*"` specifier.
- Replace with a cursor walk finding the first `identifier` named child:
  `let alias = clause_child.named_children(&mut cursor).find(|c| c.kind() == "identifier")`.
- Keep the `"*"` fallback when there is no alias.

### 1.4 `brahm/tests/milestone03_stage02_dependencies.rs` (+1)
- Add `assert_eq!(wildcard_imp.specifiers[0].local_name(), "path");` after the
  `ImportKind::Wildcard` assertion (line ~98). This is the regression test for 1.3 and
  the foundation of namespace-import call resolution.

**Gate:** `cargo test -p brahm` — everything above is additive except 1.3, which only
fixes a dead branch.

---

## Stage 2 — brahm graph: the call-edge builder

### 2.1 `brahm/src/graph/engine.rs` (+31/-29): extract `dependents_with_depth`
- New pub method on `ArchitectureGraph` (before `blast_radius`):
  `pub fn dependents_with_depth(&self, id: &str, max_depth: Option<usize>) -> Option<Vec<(&GraphNode, usize)>>`.
  BFS over incoming edges, **skipping `EdgeKind::Contains`** — a file/class containing a
  function is not itself a caller. Returns node refs + BFS depth.
- Rewrite `blast_radius` to consume it: distance-1 → `direct_dependents`, else
  `transitive_dependents`. Keep `BlastRadiusReport` fields and ratio math identical.
- **Behavior change to note:** the old `blast_radius` counted *all* incoming edges
  including `Contains`, so `fila trace`'s impacted set currently includes enclosing files.
  The refactor changes trace output (fewer impacted nodes). The diff's `unify.rs` test
  rewrite (§6.2) acknowledges this. `brahm`'s own `test_04_blast_radius_impact_analysis`
  uses only `Imports` edges, so it still passes.
- Imports needed: `VecDeque`, `HashSet` already imported (engine.rs:8). `NodeIndex` no
  longer needed by blast_radius but still used elsewhere.

### 2.2 `brahm/src/graph/builder.rs` (+318/-35): replace step 6 entirely
Delete the current substring heuristic (lines 222–263) and rebuild:

**Per-repo setup (before the file loop):**
- `unique_callables(symbol_index.iter()) -> HashMap<&str, Option<&Symbol>>` — name → symbol,
  or `None` when the name is ambiguous (two definitions). Ambiguity must be *sticky*:
  `.and_modify(|v| *v = None)` on collision.
- Two import indexes from `dependency_results.imports`:
  - `namespaces: HashMap<(&Path source_file, local alias), Option<&Path resolved_target>>`
    from `ImportKind::Wildcard` imports whose specifier is `"*"`.
  - `imports: HashMap<&Path source_file, HashSet<&str>>` of *local binding names* from
    `Named | Default | Wildcard` imports (used to veto cross-file bare calls).

**Per file:**
- Collect function/method symbols declared in the file via
  `symbol_index.get_by_file(path)` (note: current API returns `Vec`, see §0), filtered by
  `SymbolKind::Function | Method`, keyed by `span.start_byte..end_byte` into `spans`.
  `let Some(path) = parsed.path.as_deref() else { continue }`.
- `local = unique_callables(spans.values().copied())` — per-file shadowing of the global map.
- `js = matches!(parsed.language, JavaScript | TypeScript | Tsx)`.
- Explicit DFS with `stack: Vec<(Node, Option<(&Symbol, EdgeKind)>)>` starting at
  `root_node()` with no owner. Owner assignment per node kind:
  - `method_definition` inside an `object` literal → parent owner re-tagged `CallsViaNested`.
  - declaration kinds (`function_declaration`, `generator_function_declaration`,
    `function_definition`, `function_item`, `method_definition`, `method_declaration`,
    `constructor_declaration`) matched against `spans` by byte range → owner with `Calls`.
  - inline callbacks (`arrow_function`/`function_expression` per `is_inline_callback`) →
    parent owner with `CallsViaCallback` (kept if already `CallsViaNested`).
  - top-level `arrow_function`/`function_expression` whose *parent* is a declaration → that
    declaration's owner with `Calls`.
  - other closure kinds → owner reset to `None` (bodies of unindexed closures are not
    attributed).
  - `_ => inherit parent owner`.
  - **Guard:** in JS files, skip subtrees when `parent.is_some() && owner.is_none()` —
    references inside declaration bodies must not be walked from the declaration itself;
    they are reached later via `LocalHelpers`.
- **`LocalHelpers`** (`#[derive(Default)]`, module-private): index each JS
  `statement_block` *before* descending (`helpers.index_block`) so references that textually
  precede declarations resolve. Records `function_declaration`/`generator_function_declaration`
  statements and `const f = () => …` / `function f() {}` values in declarations, keyed by
  name → `(block, body)`. `lookup` finds the innermost enclosing block (`.rev()` scan).
  `referenced_body` is invoked on identifier/shorthand-identifier references, rejects
  definition positions (`name` field, parameter lists) and re-visits (via
  `visited: HashSet<usize>` keyed on `Node::id()`) to terminate mutual recursion; matched
  bodies are pushed onto the stack with owner `(enclosing symbol, CallsViaNested)`.
- **Call resolution** at `call_expression`/`call` (JS/TS/C-family/Python) and
  `method_invocation` (Java) nodes, via `call_target` (unwrap parenthesized exprs) and
  `callable_identifier` (recursive identifier extraction across all 8 grammars — copy the
  diff's match arms verbatim, they're the most error-prone text in the dump; re-verify each
  node-kind string against the actual grammars):
  1. bare JS identifier: if `helpers.lookup(name, node)` hits, the call is a local helper —
     already handled, skip.
  2. `by_name()` = `local.get(name).or(global.get(name))`, flattened through `Option`
     (ambiguous → `None` → no edge).
  3. JS `member_expression` (`obj.name`): only resolve to a free function when the object
     is a namespace import (`namespaces` lookup → `exported_function`: unique, `Public`,
     `Function` symbol in the resolved module); `Some(None)` (unresolved target) → **no
     edge at all**; otherwise fall back to `by_name()` filtered to `Method` (so
     `server.serve()` can only match a method).
  4. **Bare-call veto:** `bare && callee.file_path != path && bindings doesn't contain name`
     → skip. Prevents `save()` in a file that never imports `save` from matching an
     unrelated module's `save` (the React-setter case).
- **Edge emission:** accumulate into `calls: BTreeMap<(&str caller, &str callee), EdgeKind>`
  (deterministic order), with precedence: `Calls` always wins; otherwise upgrade
  `CallsViaNested` → nothing, `CallsViaCallback` never upgrades. The diff's rule is:
  `entry(k).or_insert(kind); if kind == Calls || *edge == CallsViaNested { *edge = kind }`
  — i.e. direct beats everything; nested beats callback. Then one
  `graph.add_edge("sym:{caller}", "sym:{callee}", GraphEdge::new(kind))` per pair.
- New imports: `std::collections::{BTreeMap, HashSet}`, `crate::dependencies::ImportKind`,
  `SupportedLanguage`, `Symbol`/`Visibility`, `tree_sitter::Node`.

**Note on `exported_function` visibility:** it requires `Visibility::Public`; the JS symbol
extractor sets `Public` only for `is_exported_context` symbols (javascript.rs:156) — verify
`export function serve()` in the caller tests actually lands as `Public` under the current
extractor before relying on it.

### 2.3 `brahm/tests/graph_calls.rs` (new, +233)
- New integration test file with the `calls()` helper (parse files in-memory, build
  `SymbolIndex` via `DefaultSymbolExtractor`, `GraphBuilder::build` with
  `Default::default()` deps/structure — both result types derive `Default`, verified) plus
  the 9 tests from the diff: enclosing-function uniqueness, local/ambiguous preference,
  Rust methods & qualified calls, cross-grammar direct calls, callback ownership + direct
  precedence, helper/object-method attribution, generators as caller and target, block
  scope + recursion, member calls, callbacks in nested options.
- **Fixture adjustment:** the diff sets `file.path = Some(path.into())` after
  `registry.parse_source(...)`. Current `ParsedSource.path` is a pub field — works as-is.
- **Caveat:** `graph.outgoing_edges` yields targets; the test reads
  `target.file_path.as_ref().unwrap()` — symbols always carry `file_path`, but files parsed
  without a path fall back to `unknown.js` in the extractors; the helper always sets the
  path, so fine.

**Gate:** `cargo test -p brahm` (graph_calls + all milestones).

---

## Stage 3 — fila-cli unify layer

### 3.1 `fila-cli/src/unify/mod.rs` (+60/-37)
- Import `SymbolKind`; extend `Neighbor::relation` doc.
- New `pub struct CallerDefinition { qualified_name, path, line, callers: Vec<Neighbor> }`
  (`#[derive(Debug, Serialize)]`).
- New `JoinedIndex::callers(&self, name) -> Vec<CallerDefinition>`: iterate
  `symbol_index.get_by_name(name)` (returns `Vec<&Symbol>` — matches current API), keep
  `Function | Method`, attach `call_neighbors(&symbol_node_id(sym), true)`, sort by
  `(path, line)`. **Pattern note:** current `JoinedIndex` stores cloned `Symbol`s in
  `symbols_by_file`; this method borrows from `bundle.symbol_index` directly — fine, but
  it bypasses the pre-built maps (O(n) scan via `get_by_name`, which is indexed — OK).
- `call_neighbors`: drop the `relation` param; derive relation from
  `(edge.kind, incoming)` (6-arm match, §0.5); dedupe via `seen.insert(&node.id)` on
  `&str` (current code clones the id — adopt the cheaper borrow); sort by
  `(path, line, node_id)` instead of `node_id`.
- `build_hit_context`: update the two call sites; refresh `HitContext` field docs
  (callers/callees now include callback/nested edges).
- `trace`: add `path: Some(repo.to_path_buf())` to the `SearchRequest` (§0.6).
- `trace_from_results`: replace the `blast_radius` + `nodes_at` block with a single
  `dependents_with_depth(&node_id, depth).unwrap_or_default()` pass: merge every dependent
  into `impacted` at its real distance (currently flattened to 0/1), collect distance-1
  into `direct_dependents`, `total_impacted = dependents.len()`. **Delete `nodes_at`**
  (keep `impacted_node`). Note the semantic fix: `impacted` depths were previously wrong
  (everything ≥1 hop got depth 1).

### 3.2 `fila-cli/src/render.rs` (+43/-3)
- Import `CallerDefinition`, `Neighbor`.
- `call_label(&Neighbor) -> String`: private helper mapping the four `_via_*` relations to
  ` (via callback)` / ` (via nested function)` suffixes; use it in
  `expanded_search_text` for both callers and callees.
- New `callers_json_value` / `callers_json` / `callers_text` following the existing
  `*_json_value` (pure) + `*_json` (write) + `*_text` triad. The value builder must use
  the existing `versioned([...])` helper — **the diff shows a bare `versioned([...])` tuple
  form; current `render.rs:31` takes `impl IntoIterator<Item = (&str, Value)>`, which the
  array literal satisfies — verify**.
- `callers_text` layout: `path:line qualified_name` header per definition, ` (no callers
  found)` when empty, one caller per indented line with optional `:line`.

---

## Stage 4 — fila-cli command wiring

### 4.1 `fila-cli/src/main.rs` (+31)
- `Command::Callers(CallersArgs)` variant + `CallersArgs` struct (`name`,
  `#[arg(long)] path`, `format`), placed next to `TraceArgs`.
- **Current-tree drift:** the enum now also has `Command::Config` (added after the diff's
  base). Insert `Callers` after `Trace` and add `Command::Callers(a) => a.format` and the
  dispatch arm — but note current `format` matching also has `Command::Config(a) =>
  a.format()`; keep it.
- `run_callers`: `JoinedIndex::load(repo)` → `index.callers(&args.name)` → render.
  **Deviation from current patterns:** every other analysis command (`run_trace`,
  `run_index`, `run_search`) resolves `FilaConfig` first (`load_for_indexing` /
  `find_or_error`) and honors `--config`; the diff's `run_callers` takes no `config` flag.
  Decide: either mirror the diff (callers ignores fila.toml — acceptable if documented as
  "no config needed", since brahm's own `analyze` errors without a loadable config anyway
  via `find_or_error`), or add `--config` for consistency. Flag this to the user.
  Also: other commands call `set_offline_flag()`; callers needs no network, so it's
  harmless but unnecessary — the diff omits it, keep it omitted.

### 4.2 Tests
- **`fila-cli/tests/callers.rs` (new, +127):** port the 4 tests verbatim
  (missing-vs-unused distinction, callback relations + import veto, nested relation +
  label, namespace-import member resolution). They use `hermetic::isolate()`, `tempfile`,
  `CARGO_BIN_EXE_fila` — all available; `tempfile` is already a dev-dependency.
- **`fila-cli/tests/contract.rs` (+16):** add `callers_document_pins_key_sets` using the
  existing `neighbor()` fixture and `assert_doc_keys`/`assert_keys` helpers; add
  `render::callers_json_value(...)` to `every_document_is_one_line_one_document`.
- **`fila-cli/tests/unify.rs` (+25/-17):** rewrite the two trace tests to tempfile-based
  repos (`auth.ts` chain: validate ← login ← submit) with the stronger assertions
  (`total_impacted == 1`, `direct_dependents[0].name == "main"` for the fixture repo,
  depth-0 closure size 2, unbounded finds `submit` at depth 2). **This drops coverage of
  the `fixture_d_mixed` trace path** — the diff's rationale is that the new
  `Contains`-skipping traversal changes fixture expectations. Check whether
  `trace_without_seeds_is_empty_not_an_error` (fixture-based, line 259) still passes; the
  diff leaves it untouched, so it should.

**Gate:** `cargo test -p fila-cli` (no `--features ml` needed; callers is index-free —
that's the headline property tested by `callers_needs_no_index...`).

---

## Stage 5 — dgrep JSON-purity (independent; can land separately)

The `fila callers` work doesn't need this; it's bundled in the diff because
`--format json` must emit exactly one document.

### 5.1 `println!` → `info_print!`
- `dgrep/src/embed/batch.rs` (3 sites: lines 97, 110, 134), `dgrep/src/embed/cache.rs`
  (136, 149, 170), `dgrep/src/vectordb/store.rs` (187, 219, 233, 245, 431, 446).
- Add `use crate::info_print;` to `batch.rs` and `cache.rs`. **`store.rs` already has the
  import (line 2) and already mixes both macros** — the diff's hunk for store.rs assumes
  the import was added there too; skip that line. `embedder.rs` is already converted.
- Macro is `#[macro_export]` (output.rs:21) so `crate::info_print` works from any dgrep
  module — matches how `store.rs` and `embedder.rs` import it today.

### 5.2 `fila-cli/src/main.rs`: wire dgrep quiet mode
- After `init_logging(...)` in `run()`:
  `::demongrep::output::set_quiet(cli.quiet || format == OutputFormat::Json);`
- **Pattern note:** current main.rs has no `demongrep::output` usage at all; dgrep's quiet
  flag defaults to `false`, so this is the first wiring. The crate alias in fila-cli is
  `demongrep = { path = "../dgrep" }` (Cargo.toml:19), so `::demongrep::output::set_quiet`
  is right.

### 5.3 `fila-cli/tests/json_stdout.rs` (new, +49)
- Two `#[cfg(feature = "ml")]` tests (report-with-index, first-index) — port as-is; they
  need the `ml` feature gate already declared in fila-cli/Cargo.toml:45 and `hermetic` +
  `tempfile`. Not runnable in CI without models; that's the existing convention.

---

## Stage 6 — docs

### 6.1 `README.md` (+30/-8)
- Add `callers` to the command list, a "Find callers" section with the relation/label table
  and the name-matching caveats paragraph. Reconcile with the current README (the diff's
  base mentions `fila model download minilm-l6-q`; current README wording may differ after
  the config work — apply the *content*, re-flow into the existing structure).

### 6.2 Out of scope / deliberately skipped from the diff
- **Comment banners & stray prose** at the top of the dump (anyhow error notes, LMDB sandbox
  notes, commented-out `[[bench]]` blocks, cross-crate consistency test notes) — these are
  annotations of *other* changes, not part of the callers feature. Do not implement.
- **Benchmark files** — the diff explicitly comments them out (sandbox denies heed/LMDB).
- The `SearchRequest::new(query)` base constructor exists already; no change needed.

---

## Suggested commit sequence

1. `brahm: symbol generator declarations + namespace import alias fix (+test)` (§1)
2. `brahm: AST-based call graph edges with callback/nested attribution; blast radius via dependents_with_depth (+graph_calls tests)` (§2)
3. `fila: fila callers command + caller/callee relations in unify & render (+tests)` (§3, §4)
4. `dgrep/fila: route progress output through info_print; quiet under --format json (+json_stdout tests)` (§5)
5. `docs: README callers section` (§6)

Each stage compiles and passes tests independently; 3 depends on 1–2, 4 and 5 are
independent of everything.

## Open questions to confirm before coding

1. `run_callers` without `--config`/`FilaConfig` (Stage 4.1) — diff behavior vs. project
   convention; also confirm whether brahm `analyze` failing on a missing-but-required
   config affects repos without `fila.toml` in practice (`find_or_error` falls back to
   defaults per config.rs:311, so probably fine).
2. Trace test rewrite dropping `fixture_d_mixed` coverage — keep both (adjust fixture
   expectations) or follow the diff exactly?
3. Whether to split Stage 5 into its own PR (it's a separate concern the diff merely
   bundled).