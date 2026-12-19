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

| #   | Step                                                                                                                                               | %   | Lines                           |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------- | --- | ------------------------------- |
| 1.1 | Move `OutputFormat` enum from `brahm/src/cli/mod.rs` into `brahm/src/reporting/mod.rs` (re-export from `brahm::cli` if churn reduction is desired) | 100% | `brahm/src/reporting/mod.rs:18-25` |
| 1.2 | Update imports in `brahm/src/reporting/mod.rs`                                                                                                     | 100% | `brahm/src/reporting/mod.rs:11-16` |
| 1.3 | Update `use brahm::cli::OutputFormat` in `fila-cli/src/brahm.rs`                                                                                   | 100% | `fila-cli/src/brahm.rs:149,151` |
| 1.4 | Remove the `OutputFormat` definition from `brahm/src/cli/mod.rs` (keep re-export until Stage 2 deletes the module)                                 | 100% | `brahm/src/cli/mod.rs:12-53` (manual `ValueEnum` impl + re-export) |

- [x] **Stage 1 complete**
- Verifiable state: `cargo check -p brahm -p fila-cli` passes and `brahm/src/reporting` no longer imports from `crate::cli`.

Stage 1 notes (deviations from the original sketch):

- `ValueEnum` cannot live on the enum in `reporting` without pulling clap into the
  lib. A manual `clap::ValueEnum` impl for `OutputFormat` lives in `brahm/src/cli/mod.rs`
  instead (`brahm/src/cli/mod.rs:15-53`).
- Gating `pub mod cli` behind `bin` exposed that integration tests import `brahm::cli`:
  `milestone01_foundation` and `milestone02_cli` are now `#![cfg(feature = "bin")]`
  (they are pure CLI tests); `milestone06_stage02_reporting` keeps its single CLI test
  (`test_05`) gated; `milestone06_reporting`, `milestone07_stage02_validation`, and
  `milestone07_verification` now import `OutputFormat` from `brahm::reporting`.
  These tests die with the cli module in Stage 2.
- `clap` is now an optional dependency gated on the `bin` feature (`brahm/Cargo.toml:39,45`),
  so `cargo check -p brahm` no longer builds it for the lib. Stage 2 step 2.5 removes it outright.
- Verified: `cargo clippy --workspace --all-targets` (default and `--features brahm/bin`)
  clean; `cargo test --workspace` passes except the 6 known dgrep vectordb/LMDB sandbox
  failures (pre-existing, listed in Verification); `brahm/src/reporting` has no `crate::cli` imports.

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

| #   | Step                                                                                                                                                                                                                                                          | %   | Lines                                     |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --- | ----------------------------------------- |
| 2.1 | Move `execute_init` logic into the brahm lib (e.g. `brahm::config::init_default`), decoupled from `InitArgs`/clap: take a target path + `force` flag, keep the exists/`--force` guard and its tests. No CLI exposure — future `fila config init` will call it | 100% | `brahm/src/config/mod.rs:10-47,250-274` |
| 2.2 | Delete `brahm/src/main.rs`                                                                                                                                                                                                                                    | 100% | — (deleted)                       |
| 2.3 | Delete `brahm/src/cli/` (module, `handlers.rs` + tests)                                                                                                                                                                                                       | 100% | — (deleted)                          |
| 2.4 | Remove `pub mod cli;` from lib                                                                                                                                                                                                                                | 100% | `brahm/src/lib.rs`                     |
| 2.5 | Remove `[[bin]]`, `bin` feature, `clap` dep, and `tracing-subscriber` dep from `brahm/Cargo.toml`                                                                                                                                                             | 100% | `brahm/Cargo.toml`            |

- [x] **Stage 2 complete**
- Verifiable state: `cargo check --workspace` and `cargo test -p brahm -p fila-cli` pass; `grep -r "brahm::cli"` returns nothing; `cargo build -p brahm --no-default-features` produces no binary target; the init logic exists in the brahm lib with passing tests and no CLI dependency.

Stage 2 notes:

- `init_default(target: &Path, force: bool) -> Result<PathBuf>` lives in
  `brahm::config` (`brahm/src/config/mod.rs:10`); ported tests
  (`test_init_default_creates_file`, `test_init_default_toml_target`) cover the
  directory, exists/force-guard, and explicit `.toml` target branches.
- `prepare_scan_config` tests died with the cli module (its logic is covered by
  fila-cli's `analyze` tests); pure CLI-parse tests `milestone01_foundation.rs`
  and `milestone02_cli.rs` deleted, `test_05` removed from
  `milestone06_stage02_reporting.rs`.
- Also removed the broken `brahm/Dockerfile` (built the deleted binary, per user)
  and refreshed `brahm/README.md` to point at `fila-cli` as the CLI surface.
- Verified: `cargo clippy --workspace --all-targets` clean; `cargo test -p brahm
  -p fila-cli` all green; `cargo metadata` shows brahm has a single `lib` target;
  `cargo build -p brahm --no-default-features` succeeds.

---

## Stage 3 — Retire the standalone `demongrep` binary

Decision (made during execution): remove the `demongrep` bin — fila-cli is the
only consumer-facing surface.

| #   | Step                                                                                                                                   | %   | Lines                    |
| --- | -------------------------------------------------------------------------------------------------------------------------------------- | --- | ------------------------ |
| 3.1 | Remove `demongrep`'s standalone bin under the Stage 2 pattern: delete `src/main.rs` and `src/cli/` (doctor/setup were TODO stubs, no logic loss), drop `[[bin]]`, the `bin` feature, and the optional `clap`/`tracing-subscriber` deps | 100% | — (deleted) |
| 3.2 | Repoint stale user-facing guidance in the dgrep lib from `demongrep index/search` to `fila index/search` (search/index/server/mcp modules), and update `dgrep/README.md` + `CONTRIBUTING.md` | 100% | `dgrep/src/{search,index,server,mcp}/mod.rs` |

- [x] **Stage 3 complete**
- Verifiable state: `cargo check --workspace` (and `--features server,mcp`) passes; `cargo metadata` shows demongrep has no bin target; `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` passes except the 6 known dgrep vectordb/LMDB sandbox failures.

Stage 3 notes:

- The `cli` module was never re-exported from `lib.rs`; nothing outside
  `main.rs` used it. `doctor.rs`/`setup.rs` printed TODO stubs — deleted without
  porting (unlike Stage 2's `execute_init`).
- `demongrep::index()`'s legacy `_force` parameter and the `search` prefix-warning
  string were left functionally untouched (only the command name in the string
  changed); a `fila`-level `--force` re-index does not exist yet since
  `demongrep::index` ignores `force` — pre-existing behavior, unchanged here.
- Verified: fmt clean; clippy clean except the pre-existing
  `global_store_migration` needless_borrow warning; workspace tests green except
  the 6 known LMDB sandbox failures.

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
- After Stages 2–3, neither brahm nor dgrep needs `clap`; the workspace `clap`
  entry serves only fila-cli (supersede the original sketch accordingly).

| #   | Step                                                                                                                                                                | %   | Lines                                 |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --- | ------------------------------------- |
| 4.1 | Migrate dgrep `thiserror` 1.0 → 2.0; fix any derive fallout                                                                                                         | 100% | `dgrep/Cargo.toml` (dep was unused in `dgrep/src` — no derive fallout) |
| 4.2 | Bump dgrep `tempfile` dev-dep 3.13 → 3.14                                                                                                                           | 100% | `dgrep/Cargo.toml`                   |
| 4.3 | Add `[workspace.dependencies]` table to root `Cargo.toml` (see below)                                                                                               | 100% | `Cargo.toml:5-27`                    |
| 4.4 | Replace shared dep declarations in `brahm`, `dgrep`, `fila-cli`, `fila-hash` with `{ workspace = true }`, keeping member-local keys (`optional`, additive features) | 100% | all member `Cargo.toml`s             |
| 4.5 | Verify single-version resolution: `cargo tree -d` (ignore transitives pinned by `ort`/`tantivy`)                                                                    | 100% | —                                    |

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

- [x] **Stage 4 complete**
- Verifiable state: `cargo build --workspace` and `cargo test --workspace` pass (dgrep `ml` tests are on-demand only); `cargo tree -d` shows one `thiserror` and no duplicate shared crates; `cargo publish --dry-run -p brahm` / `-p demongrep` expand cleanly.

Stage 4 notes:

- dgrep never actually used its `thiserror` dep (no `#[derive(Error)]` anywhere
  in `dgrep/src`); the bump to 2.0 was trivial. `thiserror 1.0.69` still
  appears in `cargo tree` but only as a transitive of `tantivy`/`arroy`
  (the plan's ort/tantivy-pinned exception).
- `tracing-subscriber` is declared in the workspace table with `env-filter`;
  fila-cli adds `fmt` locally (`{ workspace = true, features = ["fmt"] }`).
  No member uses `tracing-subscriber` anymore after Stages 2–3 except fila-cli.
- `tree-sitter-language` (brahm-only) and dgrep-unique deps stay member-local
  per the plan rules.
- CONTRIBUTING.md updated: the "`bin` features gate the standalone binaries"
  section and TODO items referencing `clap? cli?` trimming are stale after
  Stages 2–3 and were corrected.
- Verified: `cargo check --workspace` and `--all-features` (dgrep) pass;
  `cargo build --workspace` and `cargo test --workspace` pass except the 6
  known LMDB sandbox failures; `cargo tree -d` shows no duplicate shared
  crates; fmt/clippy clean (except the pre-existing dgrep
  `global_store_migration` warning); `cargo package -l` expands for both
  crates. Full `cargo publish --dry-run` needs network (crates.io) and must
  be run outside the sandbox.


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
