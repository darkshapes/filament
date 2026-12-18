# Plan: `fila-cli` — call `brahm` as a library and access its products before disk dump

Goal: a new `fila-cli` package that consumes `brahm` as a **library** (not by shelling
out to the `brahm` binary), invokes the analysis pipeline, holds the in-memory products
(`RepositoryReport`, `ArchitectureAnalysisBundle`) so they can be inspected/consumed
programmatically, and only then serialises them to disk via `brahm::reporting`.

Key facts established from the codebase (read-only survey):

- `brahm` already exposes `[lib] name = "brahm" path = "src/lib.rs"` in `brahm/Cargo.toml`
  — no crate surgery is required; it is consumable as a path dependency today.
- Entry points the CLI will call:
  - `brahm::cli::prepare_scan_config(&ScanArgs)` → `(BrahmConfig, PathBuf)`
    (`brahm/src/cli/handlers.rs:46`)
  - `brahm::analysis::run_repository_analysis(&repo, config)` → `Result<RepositoryReport>`
    (`brahm/src/analysis/aggregator.rs:20`)
  - `brahm::architecture::ArchitectureEngine::new().analyze(&repo, &report)`
    → `Result<ArchitectureAnalysisBundle>` (`brahm/src/architecture/engine.rs:42`)
  - `brahm::reporting::dispatch_reports` / `dispatch_architecture_reports`
    (`brahm/src/reporting/mod.rs:40`, `:83`) — the "dump to disk" step.
- Products live in `brahm/src/models/mod.rs` (`RepositoryReport` at line 180) and
  `brahm/src/architecture/types.rs` (`ArchitectureAnalysisBundle`, etc.).
- The repo root currently has no workspace `Cargo.toml`; `brahm` and `dgrep` are
  independent crates.

---

## Stage 1 — Scaffold the `fila-cli` crate

| # | Step | % | Code reference (line numbers) |
|---|------|---|-------------------------------|
| 1.1 | Create `fila-cli/Cargo.toml` with `name = "fila-cli"`, edition 2021, `rust-version = "1.80"` to match `brahm` | 0% | model on `brahm/Cargo.toml:1-8` |
| 1.2 | Add path dependency `brahm = { path = "../brahm" }`; mirror runtime deps needed by the CLI: `clap` (derive), `anyhow` or `thiserror`, `tracing` + `tracing-subscriber` | 0% | `brahm/Cargo.toml:10-13,28-30` |
| 1.3 | Declare `[lib] name = "fila_cli" path = "src/lib.rs"` and `[[bin]] name = "fila" path = "src/main.rs"` | 0% | `brahm/Cargo.toml:41-49` |
| 1.4 | Create `fila-cli/src/lib.rs` and `fila-cli/src/main.rs` skeletons | 0% | n/a (new files) |

- [ ] Stage 1 complete
- **Verifiable state:** `cargo build -p fila-cli` (or `cargo build` inside `fila-cli/`)
  succeeds and produces a `fila` binary that prints `--help`.

## Stage 2 — Library layer: wrap the brahm pipeline behind a callable API

Purpose: give callers (the CLI binary, tests, and future embedders) a function that
returns the products **before** anything touches disk.

| # | Step | % | Code reference (line numbers) |
|---|------|---|-------------------------------|
| 2.1 | Define a neutral input type in `fila-cli` (e.g. `ScanRequest { repository: PathBuf, config: Option<PathBuf>, exclude: Vec<String>, no_hash: bool, follow_symlinks: bool, arch: bool }`) — decoupled from `brahm::cli::ScanArgs`' clap-only shape where practical | 0% | shape mirrors `brahm/src/cli/mod.rs:79-112` |
| 2.2 | Define an output type holding the in-memory products: `AnalysisProducts { config: BrahmConfig, report: Option<RepositoryReport>, architecture: Option<ArchitectureAnalysisBundle> }` | 0% | `brahm/src/models/mod.rs:180`, `brahm/src/architecture/types.rs` |
| 2.3 | Implement `pub fn analyze(req: ScanRequest) -> Result<AnalysisProducts>` in `fila-cli/src/lib.rs`: validate path, load config, call `run_repository_analysis`, optionally call `ArchitectureEngine::analyze` | 0% | calls `brahm/src/cli/handlers.rs:46`, `brahm/src/analysis/aggregator.rs:20`, `brahm/src/architecture/engine.rs:42` |
| 2.4 | Implement `pub fn dump(products: &AnalysisProducts, format, output_dir) -> Result<()>` as the *only* disk-writing function, delegating to `brahm::reporting::dispatch_reports` / `dispatch_architecture_reports` | 0% | `brahm/src/reporting/mod.rs:40,83` |
| 2.5 | Keep `analyze` and `dump` separate so products are accessible between the two calls (the core requirement) | 0% | n/a |

- [ ] Stage 2 complete
- **Verifiable state:** a unit test in `fila-cli` calls `analyze` against `brahm/fixtures`
  (or a `tempdir`) and asserts `products.report.is_some()` **with no output directory
  created** — proving products exist pre-dump.

## Stage 3 — Binary layer: `fila` CLI drives the library

| # | Step | % | Code reference (line numbers) |
|---|------|---|-------------------------------|
| 3.1 | Define clap `Cli`/`Commands` in `fila-cli/src/main.rs` (at minimum `scan`, `arch`, plus global `--format`, `--output`, `--exclude`, `--config`, `--verbose`) | 0% | mirror `brahm/src/cli/mod.rs:26-112` |
| 3.2 | `main` parses args → builds `ScanRequest` → calls `fila_cli::analyze` → (optionally inspects/summarises products in memory) → calls `fila_cli::dump` | 0% | n/a |
| 3.3 | Wire structured logging (tracing) the same way `brahm`'s main does | 0% | `brahm/src/main.rs:14-31` |
| 3.4 | Map errors to exit codes (`ExitCode::SUCCESS` / `FAILURE`) | 0% | `brahm/src/main.rs:72-79` |

- [ ] Stage 3 complete
- **Verifiable state:** `fila scan <fixture> --format json --output /tmp/x` writes reports,
  and a `--dry-run` (or equivalent) invocation produces terminal output with **no** files
  written, demonstrating pre-dump product access.

## Stage 4 — Workspace integration (optional, recommended)

| # | Step | % | Code reference (line numbers) |
|---|------|---|-------------------------------|
| 4.1 | Add root `Cargo.toml` with `[workspace] members = ["brahm", "fila-cli"]` | 0% | n/a (new file) |
| 4.2 | Verify `cargo build --workspace` and `cargo test --workspace` pass | 0% | n/a |
| 4.3 | Update root `README.md` build/usage sections to mention `fila` | 0% | `README.md:20-31` |

- [ ] Stage 4 complete
- **Verifiable state:** `cargo test --workspace` is green from the repo root.

## Stage 5 — Tests

| # | Step | % | Code reference (line numbers) |
|---|------|---|-------------------------------|
| 5.1 | `fila-cli/tests/analyze.rs`: end-to-end test that `analyze` returns populated products for a fixture repo | 0% | fixture: `brahm/fixtures/` |
| 5.2 | Assert no disk side effects from `analyze` alone (output dir absent until `dump`) | 0% | n/a |
| 5.3 | Assert `dump` writes expected files for json/markdown formats | 0% | `brahm/src/reporting/json.rs`, `markdown.rs` |
| 5.4 | CLI integration test (assert_cmd or std::process) for `fila --help` and a full scan | 0% | n/a |

- [ ] Stage 5 complete
- **Verifiable state:** `cargo test -p fila-cli` passes all tests.

---

## Open questions (to resolve before execution)

1. Should `fila-cli` reuse `brahm::cli::ScanArgs` directly (less code, couples to clap
   types) or define its own `ScanRequest` (cleaner library boundary)? Plan assumes the
   latter (step 2.1).
2. Should a workspace `Cargo.toml` be added now (Stage 4) or deferred?
3. Package name confirmation: `fila-cli` package, `fila` binary (matches root README)?

*This is the documentation phase. No code will be changed until explicitly commanded.*