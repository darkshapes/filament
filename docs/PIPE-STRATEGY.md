# Pipe-First Search Strategy for `fila`

Status: draft, awaiting approval. No code changes yet.

## 1. Objective

Make `fila` a chainable retrieval system where each stage's JSON output feeds the
next stage's input, so an autonomous agent (or a human at a shell) can scan a
codebase with fewer round-trips and less context consumption than a
`grep`/`sed`/`read` loop.

Target chain:

```sh
fila report --path . -o .fila -f json \
  | fila search "auth middleware" --candidates-from .fila/report.json -m 10 -f json -q \
  | fila trace --from-stdin --depth 2 -f json -q \
  | jq -c '{impacted: [.impacted[].name]}'
```

Three properties define the design:

1. **Chainable.** Every stage accepts the previous stage's document on stdin.
2. **Bounded output.** Agent-facing runs emit one compact JSON document with
   hard caps on size, so a chain never floods the caller's context.
3. **Terse flags.** Single-letter short flags for hot-path tuning (`-c` model,
   `-m` results, `-q` quiet); spelled-out long flags for structural options
   (`--candidates-from`, `--from-stdin`, `--max-bytes`).

## 2. Non-goals

- **No pre-retrieval filtering.** Filtering the ANN or BM25 legs before
  retrieval would trade recall for speed. Candidate narrowing is a
  post-retrieval filter applied before reranking.
- **No graph-subset mode in `report`.** "Show me the graph narrowed to these
  hits" is `trace`'s job (seeded traversal). Adding a narrowed `report` would
  duplicate it.
- **No new search algorithms.** Hybrid fusion, RRF, and reranking stay as they
  are. The work is plumbing: input seams, output budgets, aliases.
- **No persistence of flags into `fila.toml`.** Overrides stay per-run.

## 3. Current state (verified against the code)

- `fila search` (`fila-cli/src/main.rs:63`) supports `-m`, `--rerank`,
  `--vector-only`, `--rrf-k`, `--rerank-top`, `--filter-path`, `--expand`,
  `-f text|json`. JSON output is one compact document
  (`render.rs::search_json_value`): `{schema_version, query, results[], timing}`.
- `fila trace` (`main.rs:194`) accepts only a natural-language query. It calls
  `unify::trace`, which runs a search and then `unify::trace_from_results`
  (`unify/mod.rs:510`) — the latter already accepts pre-computed
  `SearchResult` slices and is documented as "usable without a database", but
  no CLI flag reaches it.
- `fila report` (`main.rs:160`) emits architecture JSON including `hotspots`,
  `entry_points`, `api_routes`, `data_models`, `layers`, and
  `circular_dependencies` (`grahm/src/architecture/types.rs`).
- Search hits map to graph symbols via `Location::from_search_result` +
  `symbol_at` (0-based dgrep chunk lines converted to 1-based at the boundary).
- `-q` suppresses non-essential output and is implied by `-f json` for logging.
- `--compact` (text) prints paths only, like `grep -l`.

## 4. Changes

### 4.1 `trace --from-stdin` (keystone)

Unblocks `search | trace` chaining.

- New flag on `TraceArgs`: `--from-stdin` (bool). Mutually exclusive with the
  positional `query`.
- Behavior: read stdin, parse one JSON document, require the search schema
  (fields `query: string`, `results: array`), reject documents whose
  `schema_version` does not match the consumer's expected version with a clear
  error naming both versions.
- Call the existing `unify::trace_from_results(repo, query, &results, depth,
  entry_points)` directly. No new traversal logic.
- Line-number boundary handling stays inside `Location::from_search_result`;
  the CLI never touches raw line math.
- Tests: round-trip `search -f json` output into `trace --from-stdin` in
  `fila-cli/tests`; mismatched schema version errors; missing stdin errors
  clearly (no hang, no empty-seed silence).

### 4.2 `search --candidates-from` (accuracy)

Spend rerank budget on graph-relevant candidates.

- New flag: `--candidates-from <FILE|->`. `-` reads stdin.
- New module `fila-cli/src/candidates.rs` (keeps `main.rs` small):
  - Parse a `report` JSON document.
  - Build an allowlist from: `hotspots[].file_path`,
    `entry_points[].file_path`, `layers[].directory_paths` (prefix match),
    `api_routes` file paths. Each source is opt-in by presence; an empty
    allowlist is an error ("candidate document contains no usable paths"),
    not a silent pass-through.
  - Validate `schema_version`; clear error on mismatch.
- Apply as a post-retrieval, pre-rerank filter in the existing filter/dedupe
  stage of `fila-cli/src/dgrep.rs`. Hits outside the allowlist are dropped
  before reranking; `-m` then applies to the filtered set.
- Interaction with `--filter-path`: both apply (AND).
- Tests: allowlist extraction from each report section; filter drops non-
  candidates; empty allowlist errors; schema mismatch errors.

### 4.3 Bounded output for agents (token budget)

- New flag on all JSON-emitting commands: `--max-bytes <N>`. When set, the
  JSON document is emitted with `results[].content` truncated and `results[]`
  capped so the serialized document stays under `N` bytes (truncate content
  first, then drop trailing results; record what was dropped in a
  `truncated: {content: bool, results: usize}` field so consumers can tell).
- Extend `--compact` to JSON: paths, line ranges, kind, score only; no
  content, no context fields.
- Document the agent contract: `-f json -q` emits exactly one compact
  document, no diagnostics, no timing unless `--scores`.
- Tests: `--max-bytes` bound holds for oversized results; `truncated` fields
  accurate; `--compact -f json` omits content.

### 4.4 Terse argument aliases

- `-c <MODEL>` short alias for `--model` on `search`, `index`, `trace`.
- Keep structural options spelled out: `--candidates-from`, `--from-stdin`,
  `--max-bytes`, `--from-stdin`.
- Convention (documented in the README usage section): single-letter flags are
  hot-path tuning; long flags are structural. No conflicts with existing
  shorts (`-m`, `-q`, `-c` is currently unused on `search` — verify against
  `--content`'s `-c` before shipping; if taken, use `-M` or skip the alias).

### 4.5 Schema contract and documentation

- Every JSON document already carries `schema_version` via
  `render.rs::versioned()`. Make version checking a hard error on mismatch in
  every consumer (`trace --from-stdin`, `search --candidates-from`) rather
  than silent acceptance.
- New `docs/PIPES.md`:
  - The canonical chains (`report -> search -> trace`, and variants).
  - The JSON shape each stage emits and consumes, with schema versions.
  - The agent contract (`-f json -q`, `--max-bytes`, `--compact`).
  - Worked examples with `jq` extraction for common agent needs
    (paths only, names only, impacted sets).
- Fix the stale `docs/CONFIG.md` claim that `-m`, `--rrf-k`, `--rerank-top`
  persist into `fila.toml` (they are per-run overrides).

## 5. File-level impact

| File | Change |
| --- | --- |
| `fila-cli/src/main.rs` | New flags on `TraceArgs`, `SearchArgs`; arg wiring; `-c` alias |
| `fila-cli/src/candidates.rs` | New: report parsing, allowlist extraction, validation |
| `fila-cli/src/dgrep.rs` | Post-retrieval candidate filter hook in the search pipeline |
| `fila-cli/src/render.rs` | `--max-bytes` truncation, `truncated` fields, JSON `--compact` |
| `fila-cli/src/unify/mod.rs` | No change (reuse `trace_from_results`) |
| `fila-cli/tests/` | New tests per change above |
| `docs/PIPES.md` | New |
| `docs/CONFIG.md` | Fix persistence claim |
| `README.md` | Usage section: aliases, agent contract, one chain example |

## 6. Sequencing

Each step is independently shippable and reversible.

1. **`trace --from-stdin`** — unblocks all chaining. Smallest change.
2. **`search --candidates-from`** — accuracy win; depends on nothing in step 1.
3. **Bounded output** (`--max-bytes`, JSON `--compact`) — token budget.
4. **`-c` alias + `docs/PIPES.md` + CONFIG.md fix** — polish and docs.

Steps 1 and 2 can proceed in parallel; 3 and 4 depend on neither.

## 7. Risks and mitigations

- **Schema drift between stages.** Mitigation: hard version checks with clear
  errors naming producer and consumer versions; `docs/PIPES.md` states the
  contract.
- **Empty or hostile candidate documents.** Mitigation: empty allowlist is an
  error, not a silent pass-through; paths are validated as relative repo paths.
- **`--max-bytes` truncation surprises.** Mitigation: explicit `truncated`
  fields in the document; truncation only ever drops content, never
  reorders or invents results.
- **`-c` alias collision.** Mitigation: verify against existing short flags at
  implementation time; skip the alias if taken rather than shadowing.
- **Scope creep into graph subsetting.** Mitigation: non-goals in section 2;
  subsystem narrowing routes to `trace`.

## 8. Open questions

- Should `--candidates-from` accept arbitrary JSON arrays of paths (not just
  `report` documents), to allow `jq`-produced allowlists from any source?
  Proposal: yes, accept a bare `{"paths": [...]}` document in addition to
  full report documents.
- Should `trace --from-stdin` also accept a `trace` document (chain traces)?
  Proposal: no, out of scope; revisit if a use case appears.
- Default `--max-bytes` when unset: unlimited (current behavior) or a
  conservative default? Proposal: unlimited by default; agents opt in
  explicitly.

## 9. Definition of done

- `search -f json | trace --from-stdin -f json` works end-to-end on this repo.
- `search --candidates-from <report.json>` measurably concentrates rerank
  slots on graph-relevant files (verified by a test fixture).
- `--max-bytes` bounds emitted document size in tests.
- `docs/PIPES.md` documents every chain with worked examples.
- All new code has behavior tests in `fila-cli/tests/`; no file exceeds 200
  lines; `cargo clippy` and `cargo test` clean.