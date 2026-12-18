# Plan: `fila-cli` — call `dgrep` (`demongrep`) as a library and access its products

Goal: a new `fila-cli` package that consumes the `dgrep` crate (package name
`demongrep`) as a **library** (not by shelling out to the `demongrep` binary), invokes the
index/search pipeline, holds the in-memory products (`Vec<SearchResult>`, `Vec<FusedResult>`,
store/index stats) so they can be inspected/consumed programmatically, and only then
renders/prints them.

Key facts established from the codebase (read-only survey):

- `dgrep` already exposes `[lib] name = "demongrep" path = "src/lib.rs"`
  (`dgrep/Cargo.toml:14-16`) — it is consumable as a path dependency today; no crate surgery
  is required for basic consumption.
- **The core problem:** the high-level entry points print instead of returning data:
  - `demongrep::index::index(path, dry_run, force, global, model)` → `Result<()>`, prints
    progress and writes the store to disk (`dgrep/src/index/mod.rs:203`).
  - `demongrep::index::stats(path)` → `Result<()>`, prints stats (`dgrep/src/index/mod.rs:660`).
  - `demongrep::search::search(query, ...)` → `Result<()>` with **15 positional args**; it
    computes results in memory but renders them via `println!` (JSON line at
    `dgrep/src/search/mod.rs:322`, colored terminal output at `:339-570`).
  - `demongrep::cli::run()` is clap-bound (`Cli::parse()` inside, `dgrep/src/cli/mod.rs:163-164`)
    and must not be reused by another CLI.
- The data products already exist as public types and _are_ accessible — the refactor is
  about plumbing, not new types:
  - `demongrep::vectordb::SearchResult` (`dgrep/src/vectordb/store.rs:479-496`) — path, line
    range, kind, signature, docstring, content, context prev/next, distance/score.
  - `demongrep::rerank::FusedResult` (`dgrep/src/rerank/mod.rs:20-33`) — chunk id, RRF score,
    vector/FTS scores and ranks.
  - `demongrep::database::{DatabaseManager, Database, DatabaseType, CombinedStats}`
    (re-exported in `dgrep/src/lib.rs:28`); `demongrep::vectordb::StoreStats`.
- The pieces a library caller needs are already `pub` and composable:
  `index::get_search_db_paths` (`dgrep/src/index/mod.rs:46`), `VectorStore`, `FtsStore`,
  `EmbeddingService`, `rrf_fusion` / `vector_only` (`dgrep/src/rerank/mod.rs`),
  `NeuralReranker` (`dgrep/src/rerank/neural.rs`).
- `Config::load()` (`dgrep/src/config/mod.rs:76`) reads global config; the CLI-level knobs
  (model, store name) live on the clap struct (`dgrep/src/cli/mod.rs:23-32`).
- The repo root has **no workspace `Cargo.toml`**; `brahm` and `dgrep` are independent crates.
- Caveat: `demongrep` pulls heavy ML deps (`fastembed`, `ort`, `tantivy`, `axum`, `rmcp`), so
  a `fila-cli` build inherits a long compile; feature flags exist only for backends
  (`coreml`/`cuda`/`tensorrt`, `dgrep/Cargo.toml:116-120`).

---

## Stage 1 — Scaffold the `fila-cli` crate

| #   | Step                                                                                                                                                                                             | %   | Code reference (line numbers)    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --- | -------------------------------- |
| 1.1 | Create `fila-cli/Cargo.toml` with `name = "fila-cli"`, edition 2021 (match `dgrep`; note `brahm` pins `rust-version = 1.80`)                                                                     | 0%  | model on `dgrep/Cargo.toml:1-12` |
| 1.2 | Add path dependency `demongrep = { path = "../dgrep" }`; mirror runtime deps needed by the CLI: `clap` (derive), `anyhow`, `tokio` (rt + macros), `tracing` + `tracing-subscriber`, `serde_json` | 0%  | `dgrep/Cargo.toml:24-26,73-76`   |
| 1.3 | Declare `[lib] name = "fila_cli" path = "src/lib.rs"` and `[[bin]] name = "fila" path = "src/main.rs"`                                                                                           | 0%  | `dgrep/Cargo.toml:14-20`         |
| 1.4 | Create `fila-cli/src/lib.rs` and `fila-cli/src/main.rs` skeletons                                                                                                                                | 0%  | n/a (new files)                  |

- [ ] Stage 1 complete
- **Verifiable state:** `cargo build` inside `fila-cli/` succeeds and the `fila` binary
  prints `--help`.

## Stage 2 — Refactor `dgrep`: extract data-returning core from the print layer

Purpose: make the products programmatically accessible. This is the only stage that touches
`dgrep` itself. Strategy: **add** core functions, keep existing `pub` signatures as thin
printing wrappers, so nothing downstream of `dgrep`'s current API breaks.

| #   | Step                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | %   | Code reference (line numbers)                                                          |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --- | -------------------------------------------------------------------------------------- |
| 2.1 | Extract a `pub struct SearchRequest` (query, max_results, per_file, content, scores, path, filter_path, model, vector_only, rrf_k, rerank, rerank_top, sync) from the 15 positional args of `search`                                                                                                                                                                                                                                                                   | 0%  | `dgrep/src/cli/mod.rs:36-93` (source of the arg list), `dgrep/src/search/mod.rs:76-92` |
| 2.2 | Add `pub struct SearchProducts { results: Vec<SearchResult>, fused: Vec<FusedResult>, timings: SearchTimings }` and `pub async fn search_core(req: &SearchRequest) -> Result<SearchProducts>` containing the current logic of `search` up to (but excluding) all `println!` rendering; re-type the private `JsonOutput`/`JsonResult`/`JsonTiming` (`search/mod.rs:17-48`) as `pub` so callers can serialize them, or return `SearchProducts` and let callers serialize | 0%  | logic to lift: `dgrep/src/search/mod.rs:93-336`; types: `:17-48`                       |
| 2.3 | Rewire the existing `search` to call `search_core` and then render (`render_search_results`, `print_json`) — behavior-identical; keep `set_quiet` handling at the wrapper boundary                                                                                                                                                                                                                                                                                     | 0%  | `dgrep/src/search/mod.rs:322,339-570`; `dgrep/src/output.rs:11`                        |
| 2.4 | Do the same for indexing: `pub struct IndexRequest { path, dry_run, global, model }`, `pub async fn index_core(req: &IndexRequest) -> Result<IndexProducts>` returning stats (files indexed/updated/deleted, db path, store stats); thin wrapper preserves current `index`                                                                                                                                                                                             | 0%  | `dgrep/src/index/mod.rs:203-612` (split at the `println!` banner blocks)               |
| 2.5 | Likewise `stats_core(path) -> Result<CombinedStats/StoreStats>` returning the numbers currently printed                                                                                                                                                                                                                                                                                                                                                                | 0%  | `dgrep/src/index/mod.rs:660-718`; `dgrep/src/database/mod.rs` (`CombinedStats`)        |
| 2.6 | Re-export the new types from `lib.rs` alongside existing re-exports                                                                                                                                                                                                                                                                                                                                                                                                    | 0%  | `dgrep/src/lib.rs:21-28`                                                               |
| 2.7 | Verify no behavior change: run `cargo run -- index <fixture>` and `cargo run -- search "auth" <fixture>` and diff output against pre-refactor runs                                                                                                                                                                                                                                                                                                                     | 0%  | `dgrep/src/main.rs:26-49`                                                              |

- [ ] Stage 2 complete
- **Verifiable state:** `cargo build` and `cargo test` inside `dgrep/` pass, the
  `demongrep` binary behaves identically, and `SearchProducts` can be constructed and
  returned from a small test **without any stdout capture** — proving products are
  accessible pre-render.

## Stage 3 — Library layer: wrap the dgrep pipeline behind a callable API in `fila-cli`

Purpose: give `fila-cli` callers (its binary, tests, future embedders) functions that
return products and a separate, explicit render step.

| #   | Step                                                                                                                                                                                                                                      | %   | Code reference (line numbers)                                    |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --- | ---------------------------------------------------------------- |
| 3.1 | Define `pub struct IndexJob { path: PathBuf, global: bool, model: Option<String> }` and `pub fn index(job: &IndexJob) -> Result<demongrep::index::IndexProducts>` delegating to `index_core`                                              | 0%  | calls `dgrep/src/index/mod.rs:203` (post-refactor `index_core`)  |
| 3.2 | Define `pub struct SearchJob { query: String, ... }` (or reuse `SearchRequest` directly if Stage 2.1 settled on sharing it) and `pub fn search(job: &SearchJob) -> Result<demongrep::search::SearchProducts>` delegating to `search_core` | 0%  | calls `dgrep/src/search/mod.rs:76` (post-refactor `search_core`) |
| 3.3 | Add `pub fn render(products: &SearchProducts, format: OutputFormat) -> Result<String>` — the _only_ presentation function; `OutputFormat::{Text, Json}`; JSON variant reuses the serialized result shape                                  | 0%  | JSON shape: `dgrep/src/search/mod.rs:17-48`                      |
| 3.4 | Keep `index`/`search` (data) and `render` (presentation) strictly separate so products are inspectable between the calls (the core requirement)                                                                                           | 0%  | n/a                                                              |

- [ ] Stage 3 complete
- **Verifiable state:** a unit test in `fila-cli` calls `search` against a temp-dir index
  built via `index` and asserts `products.results` is non-empty (or empty-but-`Ok` when no
  match) **with no stdout produced by the library calls themselves**.

## Stage 4 — Binary layer: `fila` CLI drives the library

| #   | Step                                                                                                                                                                                                     | %                                       | Code reference (line numbers)  |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- | ------------------------------ | ----------------------------------- |
| 4.1 | Define clap `Cli`/`Commands` in `fila-cli/src/main.rs`: at minimum `index`, `search`, `stats`; global `--model`, `--store`, `--format text                                                               | json`, `--path`, `--quiet`, `--verbose` | 0%                             | mirror `dgrep/src/cli/mod.rs:8-161` |
| 4.2 | `main` parses args → builds `IndexJob`/`SearchJob` → calls `fila_cli::index`/`fila_cli::search` → optionally summarizes products in memory (counts, top scores) → calls `fila_cli::render` → prints once | 0%                                      | n/a                            |
| 4.3 | Wire structured logging (tracing) mirroring `demongrep`'s main; skip subscriber for `--format json`                                                                                                      | 0%                                      | `dgrep/src/main.rs:29-45`      |
| 4.4 | Map errors to exit codes (`ExitCode::SUCCESS` / `FAILURE`); unknown-model error path preserved                                                                                                           | 0%                                      | `dgrep/src/cli/mod.rs:167-174` |

- [ ] Stage 4 complete
- **Verifiable state:** `fila search "auth" --path <fixture> --format json` emits exactly one
  JSON document on stdout (nothing else), and `fila index <fixture>` then `fila search`
  returns results — demonstrating the full pipeline through the library.

## Stage 5 — Workspace integration (optional, recommended)

| #   | Step                                                                                       | %   | Code reference (line numbers)                   |
| --- | ------------------------------------------------------------------------------------------ | --- | ----------------------------------------------- |
| 5.1 | Add root `Cargo.toml` with `[workspace] members = ["brahm", "dgrep", "fila-cli"]`          | 0%  | n/a (new file; root currently has no workspace) |
| 5.2 | Verify `cargo build --workspace` and `cargo test --workspace` pass                         | 0%  | n/a                                             |
| 5.3 | Update root `README.md` build/usage sections to mention `fila` and its dgrep-backed search | 0%  | `README.md`                                     |

- [ ] Stage 5 complete
- **Verifiable state:** `cargo test --workspace` is green from the repo root.

## Stage 6 — Tests

| #   | Step                                                                                                                                                                      | %   | Code reference (line numbers)                         |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --- | ----------------------------------------------------- |
| 6.1 | `fila-cli/tests/search.rs`: integration test — index a small fixture repo via the library, then `search` returns products with expected `path`/`start_line`/`kind` fields | 0%  | product fields: `dgrep/src/vectordb/store.rs:479-496` |
| 6.2 | Assert library calls (`index_core`/`search_core`) produce no stdout; rendering only happens in `render`                                                                   | 0%  | n/a                                                   |
| 6.3 | Assert JSON render shape matches the current `JsonOutput` schema (stable contract for agents)                                                                             | 0%  | `dgrep/src/search/mod.rs:17-48`                       |
| 6.4 | CLI integration test (`assert_cmd` or `std::process`) for `fila --help`, `fila index`, and `fila search --format json`                                                    | 0%  | n/a                                                   |
| 6.5 | Regression: existing `demongrep` tests still pass (`cargo test` in `dgrep/`)                                                                                              | 0%  | `dgrep` dev-deps: `dgrep/Cargo.toml:93-96`            |

- [ ] Stage 6 complete
- **Verifiable state:** `cargo test -p fila-cli` and `cargo test -p demongrep` both pass.

---

## Risks & notes

- **Heavy dependency tree:** `demongrep` pulls `ort`/`fastembed` (ONNX runtime downloads at
  build/run time) and `tantivy`/`axum`/`rmcp`. First `fila-cli` build will be slow and may
  need network for model binaries. Consider trimming unused deps (`axum`, `rmcp`, `tower*`)
  from `demongrep` in a separate cleanup so `fila-cli` doesn't inherit them.
- **Global state:** `output::set_quiet` (`dgrep/src/output.rs:11`) is process-global; the
  Stage 2.3 wrapper boundary keeps `fila-cli` from depending on it (rendering is its own job).
- **Disk side effects:** indexing writes `.demongrep.db` (local) or `~/.demongrep/stores`
  (global) (`dgrep/src/index/mod.rs:207-216`); tests must use temp dirs and `--global`
  avoidance to stay hermetic.

  > **Updated 2026-12-18 (storage-layout unification):** local DBs are now `<repo>/.fila.db`
  > and global stores live under `~/.config/fila/stores/<hash>` (or `$FILAMENT_HOME`);
  > model weights cache in `~/.cache/huggingface` (`FILAMENT_MODEL_CACHE` to override).
  > Legacy `.demongrep.db` / `~/.demongrep` locations are deprecated and not read;
  > re-index and delete them by hand. See `filament-storage-layout.md`.
- **Model download:** embedding needs model weights on first use (see `Commands::Setup`,
  `dgrep/src/cli/mod.rs:150-154`); tests should either pre-download or run behind a feature
  flag.

## Open questions (to resolve before execution)

1. Stage 2 shares one `SearchRequest` type between `demongrep` and `fila-cli`, or does
   `fila-cli` define its own and convert? Plan assumes the former (define once in `dgrep`).
2. Should the JSON output schema be treated as a stable public contract (agents consume it),
   i.e. frozen in Stage 2.2 tests before any refactoring?
3. Trim `demongrep`'s server/MCP deps (`axum`, `rmcp`, `tower`, `tower-http`) behind a
   feature flag now, or defer?
4. Package name confirmation: `fila-cli` package, `fila` binary — and should it also absorb
   the planned `brahm` commands from `fila-cli-brahm-library.md` (one CLI, two backends)?

_This is the documentation phase. No code will be changed until explicitly commanded._
