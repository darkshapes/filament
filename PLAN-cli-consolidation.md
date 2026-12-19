# Filament CLI Consolidation Plan

Goal: make `fila-cli` the single entrypoint for both `brahm` and `dgrep`
functionality, then consolidate the remaining shared dependencies at the
workspace root.

State: **planning only — no code changed.** Do not execute without explicit command.

---

## Stage 1 — Decouple `OutputFormat` from `brahm::cli`

`brahm::cli::OutputFormat` is not CLI logic: it is consumed by
`brahm::reporting::dispatch_reports` / `dispatch_architecture_reports` and by
`fila-cli/src/brahm.rs` (lines 149, 151). It must move before `brahm/src/cli`
is deleted.

| # | Step | % | Lines |
|---|------|---|-------|
| 1.1 | Move `OutputFormat` enum from `brahm/src/cli/mod.rs` into `brahm/src/reporting/mod.rs` (re-export from `brahm::cli` if churn reduction is desired) | 0% | `brahm/src/cli/mod.rs:60` |
| 1.2 | Update imports in `brahm/src/reporting/mod.rs` | 0% | `brahm/src/reporting/mod.rs:12` |
| 1.3 | Update `use brahm::cli::OutputFormat` in `fila-cli/src/brahm.rs` | 0% | `fila-cli/src/brahm.rs:149,151` |
| 1.4 | Remove the `OutputFormat` definition from `brahm/src/cli/mod.rs` (keep re-export until Stage 2 deletes the module) | 0% | `brahm/src/cli/mod.rs:60-86` |

- [ ] **Stage 1 complete**
- Verifiable state: `cargo check -p brahm -p fila-cli` passes and `brahm/src/reporting` no longer imports from `crate::cli`.

---

## Stage 2 — Retire the standalone `brahm` binary

Delete `brahm`'s bin target and CLI layer; fila-cli becomes the only consumer-facing surface.

Handlers audit (already done, informs this stage):

- `prepare_scan_config` (`brahm/src/cli/handlers.rs:46`) is fully reimplemented
  by `fila-cli::brahm::analyze` (`fila-cli/src/brahm.rs:93`): validation,
  canonicalization, config discovery, `no_hash` / `follow_symlinks` /
  `--exclude` overrides. Only difference: brahm creates the `--output` dir
  eagerly; fila-cli defers that to the reporting layer. No logic loss.
- `execute_init` (`brahm/src/cli/handlers.rs:11`) has **no fila-cli
  equivalent** — fila-cli's `Command` enum is `Search | Index | Report | Trace |
  Model` only (`fila-cli/src/main.rs:38`). It is a thin wrapper over
  `BrahmConfig::default().save_to_path()` plus path juggling and an
  exists/`--force` guard (~20 lines). Decision: the standalone `init` verb is
  **not** ported into fila-cli; the logic is preserved for the future
  `fila config init` command instead (see `PLAN-fila-config.md`).

| # | Step | % | Lines |
|---|------|---|-------|
| 2.1 | Move `execute_init` logic into the brahm lib (e.g. `brahm::config::init_default`), decoupled from `InitArgs`/clap: take a target path + `force` flag, keep the exists/`--force` guard and its tests. No CLI exposure — future `fila config init` will call it | 0% | `brahm/src/cli/handlers.rs:11-43,137-157` |
| 2.2 | Delete `brahm/src/main.rs` | 0% | `brahm/src/main.rs` |
| 2.3 | Delete `brahm/src/cli/` (module, `handlers.rs` + tests) | 0% | `brahm/src/cli/` |
| 2.4 | Remove `pub mod cli;` from lib | 0% | `brahm/src/lib.rs:14` |
| 2.5 | Remove `[[bin]]`, `bin` feature, `clap` dep, and `tracing-subscriber` dep from `brahm/Cargo.toml` | 0% | `brahm/Cargo.toml:13,24,44-50` |

- [ ] **Stage 2 complete**
- Verifiable state: `cargo check --workspace` and `cargo test -p brahm -p fila-cli` pass; `grep -r "brahm::cli"` returns nothing; `cargo build -p brahm --no-default-features` produces no binary target; the init logic exists in the brahm lib with passing tests and no CLI dependency.

---

## Stage 3 — (Optional) Align dgrep's bin gating

dgrep already follows the target pattern (optional `clap` behind `bin` feature,
`dgrep/Cargo.toml:26,109`). Nothing required; listed only so it is a conscious
decision.

| # | Step | % | Lines |
|---|------|---|-------|
| 3.1 | Decide whether to keep dgrep's standalone `demongrep` bin (debugging convenience) or remove it later under the same pattern as Stage 2 | 0% | `dgrep/Cargo.toml:18-21` |

- [ ] **Stage 3 complete** (or explicitly waived)
- Verifiable state: decision recorded; no build changes expected.

---

## Stage 4 — Consolidate shared deps into `[workspace.dependencies]`

End stage. Declare genuinely shared deps once in the root `Cargo.toml`; members
reference with `dep.workspace = true`.

Audit facts driving this stage:

- `Cargo.lock` resolves every shared dep to a single version **except
  `thiserror`** (1.0.69 and 2.0.21 both compile — dgrep on 1.x, brahm on 2.x).
  Migrating dgrep to 2.0 is the only real duplicate-compilation fix; the
  1.x→2.x migration is minimal (derive syntax and `#[error(transparent)]`
  compatible; only manual-trait/`#[source]` edge cases change).
- `tempfile`: dgrep dev-dep 3.13 vs brahm/fila-cli 3.14 — cosmetic, both
  resolve to 3.27.0; bump dgrep to 3.14.
- After Stage 2, brahm needs no `clap`; the workspace `clap` entry serves
  dgrep and fila-cli.

| # | Step | % | Lines |
|---|------|---|-------|
| 4.1 | Migrate dgrep `thiserror` 1.0 → 2.0; fix any derive fallout | 0% | `dgrep/Cargo.toml:29`, `dgrep/src/**` |
| 4.2 | Bump dgrep `tempfile` dev-dep 3.13 → 3.14 | 0% | `dgrep/Cargo.toml:94` |
| 4.3 | Add `[workspace.dependencies]` table to root `Cargo.toml` (see below) | 0% | `Cargo.toml` |
| 4.4 | Replace shared dep declarations in `brahm`, `dgrep`, `fila-cli`, `fila-hash` with `{ workspace = true }`, keeping member-local keys (`optional`, additive features) | 0% | all member `Cargo.toml`s |
| 4.5 | Verify single-version resolution: `cargo tree -d` (ignore transitives pinned by `ort`/`tantivy`) | 0% | — |

Proposed root table:

```toml
[workspace.dependencies]
chrono = { version = "0.4", features = ["serde"] }
clap = { version = "4.5", features = ["derive", "cargo"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
tempfile = "3.14"
thiserror = "2.0"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
walkdir = "2.5"
tree-sitter = "0.25"
tree-sitter-rust = "0.24"
tree-sitter-javascript = "0.25"
tree-sitter-typescript = "0.23"
tree-sitter-python = "0.25"
tree-sitter-go = "0.25"
tree-sitter-java = "0.23"
tree-sitter-c = "0.24"
tree-sitter-cpp = "0.23"
```

Member-side patterns:

```toml
# dgrep: optionality stays local (member-level key) so the lib never pulls clap
clap = { workspace = true, optional = true }
tracing-subscriber = { workspace = true, features = ["fmt"], optional = true }

# fila-cli: additive features compose on top of the workspace definition
serde_json = { workspace = true, features = ["preserve_order"] }
```

Rules:

- Only genuinely shared deps in the table; dgrep-unique deps (tokio, tantivy,
  fastembed, extra tree-sitter grammars, …) stay in `dgrep/Cargo.toml`.
- `optional` is never set in the workspace table — per-member only.
- Publishing is unaffected: cargo expands workspace deps at publish time.

- [ ] **Stage 4 complete**
- Verifiable state: `cargo build --workspace` and `cargo test --workspace` pass (dgrep `ml` tests are on-demand only); `cargo tree -d` shows one `thiserror` and no duplicate shared crates; `cargo publish --dry-run -p brahm` / `-p demongrep` expand cleanly.

---

## Verification (applies to every stage)

Every stage ends with the project's standard checks (see `CONTRIBUTING.md`):

```sh
cargo clippy --workspace --all-targets
cargo test --workspace
```

### Known-expected sandbox failures — do not treat as regressions

**6 tests are expected to fail inside the sandbox** because they need an
internet connection (model/weight downloads, e.g. dgrep `ml` tests) or LMDB
SysV semaphores (denied by the sandbox). These failures are expected, not
regressions introduced by this plan; the author must run them manually outside
the sandbox to confirm they still pass after each stage.

---

## Risks / notes

- `fila-hash` dev-deps include brahm and demongrep for a cross-crate
  fingerprint test; Stage 2 does not affect it (lib API unchanged except the
  `OutputFormat` move).
- Do not execute stages out of order: Stage 4 depends on Stage 2 (clap removal
  from brahm changes the shared-dep surface).