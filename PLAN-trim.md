# Filament trim plan: brahm reports & fixtures, dgrep benchmarks/examples/MCP

Goal: remove the historical audit artifacts and demo scaffolding that filament
no longer uses, relocate brahm's test fixtures under `tests/`, and delete the
dgrep MCP server — while **keeping** the dgrep HTTP server and file watcher
alive behind their feature flag, saved for a future fold-in to `fila` commands.

Depends on: nothing. Independent of `PLAN-fila-config.md` /
`PLAN-cli-consolidation.md`.

State: **executed** — all stages done on explicit command (2026-12-19).
Remaining outside the sandbox: confirm `cargo test --workspace` is fully green
(the 6 `vectordb::store` LMDB failures are sandbox-only), then commit.

---

## Findings that settle the scope

- `dgrep/src/mcp/mod.rs` is gated on `#[cfg(feature = "server")]`
  (`dgrep/src/lib.rs:13-14`) and its only entry point, `run_mcp_server`
  (`dgrep/src/mcp/mod.rs:322`), has **zero callers** in the workspace. README
  already advertises "does not rely on an MCP server" (`README.md:9`). Its two
  dependencies, `rmcp` and `schemars`, exist only for it.
- `dgrep/src/server/mod.rs` exposes exactly one public function, `serve()`
  (`dgrep/src/server/mod.rs:255`), which also has **zero callers** — but it is
  kept deliberately (see the decision below), not by oversight.
- **File change monitoring is not part of the live path.** The only consumer of
  `dgrep/src/watch/mod.rs` is `server/mod.rs:23,526,543,552,561`. The
  incremental index re-walks and diffs on every run instead:
  `dgrep/src/index/mod.rs:328-431`, `fila-cli/src/demongrep.rs:150-160`. So the
  watcher is dormant today, which is exactly why it is worth keeping rather
  than rewriting later.
- `criterion` (`dgrep/Cargo.toml:83`) is declared but no `[[bench]]` target and
  no `criterion` import exists anywhere — it is already dead.
- `dgrep/src/bench/mod.rs` is a single comment line with no users.
- `dgrep/test_incr/{main,test}.rs` are two 1-line `println!`/empty stubs
  outside any cargo target (not `src/`, not `tests/`, not declared in
  `Cargo.toml`). Nothing compiles them.
- `brahm/reports/` (13 tracked files, 2007 lines) documents Stages 03–06
  subsystems that were removed from the crate before this plan
  (`brahm/reports/BRAHM_ISSUE_REGISTER.md:5` says so itself). No code, test, or
  doc reads them; the only reference is a README structure diagram
  (`brahm/README.md:47`).
- `brahm/fixtures/` is live: 43 references from 6 test files across two crates.
  It moves, it is not deleted.

## Decision: keep `server/` and `watch/`

`serve()` and `FileWatcher` are unreferenced today, but they are the seed of a
future `fila serve` / `fila --watch` pair (CONTRIBUTING low-priority item 1).
Rewriting them against the current index path later would cost more than
carrying two feature-gated modules now, and `#![allow(dead_code)]` at
`dgrep/src/lib.rs:2` already absorbs the unused-code warnings. **This plan
therefore removes only MCP from that group** and leaves `server/`, `watch/`,
and the `server` feature intact.

The MCP removal does not disturb them: `server/` never imports `crate::database`
or `crate::mcp` (its imports are `dgrep/src/server/mod.rs:17-23`), and
`crate::database::DatabaseManager` survives because `dgrep/src/index/mod.rs:8`
uses it independently.

---

## Stage 1 — Delete `brahm/reports/`

| # | Step | % | Lines |
|---|------|---|-------|
| 1.1 | `git rm -r brahm/reports` (13 files: `BRAHM_END_TO_END_VALIDATION.md`, `BRAHM_FINAL_EXPERIMENT_REPORT.md`, `BRAHM_ISSUE_REGISTER.{md,json}`, `BRAHM_RATING.{md,json}`, `BRAHM_SCORECARD.json`, and `fixture_{a,b,c}/BRAHM_REPOSITORY_REPORT.{md,json}`) | 0% | `brahm/reports/**` |
| 1.2 | Remove the now-dangling `reports/output/` ignore rule | 0% | `brahm/.gitignore:21-22` |
| 1.3 | Drop the `reports/` row from the file-structure diagram | 0% | `brahm/README.md:47` |

- [x] **Stage 1 complete**
- Verifiable state: `brahm/reports` does not exist;
  `grep -rn "reports/" brahm/README.md brahm/.gitignore` returns nothing;
  `git status --short` lists only the 13 deletions plus the two doc edits.

## Stage 2 — Move `brahm/fixtures/` → `brahm/tests/fixtures/`

Move the four fixture trees verbatim; no fixture content changes in this stage.

| # | Step | % | Lines |
|---|------|---|-------|
| 2.1 | `git mv brahm/fixtures brahm/tests/fixtures` (49 tracked files) | 0% | `brahm/fixtures/**` |
| 2.2 | Update the relative paths in brahm's own suites — `cargo test` sets cwd to the crate root, so `fixtures/x` becomes `tests/fixtures/x` | 0% | `brahm/tests/milestone06_stage02_reporting.rs:15,58,90,126`; `brahm/tests/milestone07_stage02_validation.rs:15,200,232-235`; `brahm/tests/milestone07_verification.rs:18,42,80` |
| 2.3 | Update the cross-crate helper in fila-cli: `.join("brahm").join("fixtures")` → `.join("brahm").join("tests").join("fixtures")` | 0% | `fila-cli/tests/library.rs:17-23`; `fila-cli/tests/unify.rs:14-21` |
| 2.4 | Update the doc comment that names the old path (`//! \`brahm/fixtures/\``) | 0% | `fila-cli/tests/contract.rs:5` |
| 2.5 | Delete the `.DS_Store` files that come along (untracked; root `.gitignore:1` already ignores them) | 0% | `brahm/fixtures/.DS_Store`, `fixture_a_react/{,src/}.DS_Store`, `fixture_b_fullstack/.DS_Store` |

- [x] **Stage 2 complete**
- Verifiable state: `cargo test -p brahm` passes; `cargo test -p fila-cli`
  passes; `grep -rn '"fixtures/' brahm/tests` returns nothing (every path is
  `tests/fixtures/…`); `ls brahm/fixtures` fails.

## Stage 2b — Fixture prune & fix list (recorded, **not** executed here)

Per decision, this stage is documentation only. These are the fixture files and
tests that a follow-up trim would have to touch; none of them are removed by
Stage 2.

| File / group | Why it is a candidate | What blocks it |
|---|---|---|
| `brahm/tests/fixtures/fixture_b_fullstack/Dockerfile`, `docker-compose.yml` | Nothing runs Docker; they exist to exercise `KNOWN_CONFIGURATIONS` classification | `brahm/tests/milestone07_verification.rs:53-62` asserts both classify as `Infrastructure`. Removing them means dropping that assertion — `brahm/tests/milestone04_detection.rs:212` already covers `is_configuration_or_manifest("Dockerfile")` on a synthetic tree, so coverage is not lost |
| `brahm/tests/fixtures/fixture_b_fullstack/.env.example` | Redundant: `brahm/tests/milestone03_scanner.rs:130` and `milestone05_analysis.rs:44` both synthesize `.env.example` in a tempdir | No test reads the fixture copy. Safe to drop independently |
| `brahm/tests/fixtures/fixture_b_fullstack/.gitignore` | Only exists to un-ignore `.env` for tracking (`!.env`, `!.env.*`) | Must go together with `.env`; see next row |
| `brahm/tests/fixtures/fixture_b_fullstack/.env` | A committed fake-credential file; it is the only reason `brahm/.gitignore:7-9` needs the fixture carve-out dance | `brahm/tests/milestone07_verification.rs:68-75` requires it present and unhashed. The behaviour is already proven by `milestone05_analysis.rs:98-99` and `analysis/hasher.rs:86-93` on tempdirs. Dropping it would also let `brahm/.gitignore` lose its fixture exception |
| `brahm/tests/fixtures/fixture_c_multilingual/.github/workflows/ci.yml` | A no-op `echo "Build step"` workflow inside a fixture; CI never runs it | **Not safely removable as-is:** it is the only `.yml`/`.yaml` file in fixture_c, and `brahm/tests/milestone07_verification.rs:98` asserts `langs.contains("YAML")`. Dropping it requires adding a replacement YAML file (or renaming the workflow's contents into `config.json`-adjacent YAML) in the same commit |
| `brahm/tests/fixtures/fixture_c_multilingual/Cargo.toml` | Not a workspace member (`cargo metadata` lists only the four real crates) and no code reads it; it exists purely as manifest-detection bait | Safe to drop only if `milestone07_verification.rs` stops relying on `Cargo.toml` for Rust-ecosystem detection — `go.mod`, `pyproject.toml`, `requirements.txt`, `package.json` remain in the same fixture |
| `brahm/tests/fixtures/fixture_c_multilingual/go.mod`, `fixture_d_mixed/gateway/go.mod`, `fixture_d_mixed/worker/Cargo.toml` | Same category: inert manifests used as detection bait | Same caveat as above; `milestone04_detection.rs:190,208-212` covers manifest classification synthetically |
| `brahm/.dockerignore` | Refers to `demo/brahm-commerce-demo/` and `experiments/`, neither of which exists | Delete outright; no test depends on it |
| `brahm/README.md:45-48` structure diagram | Lists `demo/`, `experiments/`, `scripts/`, `docs/` — none exist in the crate | Fix while touching the README for Stage 1.3 |

Recommendation for the follow-up: prune `brahm/.dockerignore`,
`fixture_b_fullstack/.env.example`, and the stale `brahm/README.md` diagram rows
immediately (no test changes). Treat the `Dockerfile`/`docker-compose.yml`/`.env`
/manifest group as one commit that rewrites `milestone07_verification.rs` to
assert classification on tempdir-built trees instead of on committed fixture
files; fold `ci.yml` into that same commit, replacing it with a plain YAML file
so the language assertion still has a target.

## Stage 3 — Delete `dgrep/benchmarks/` and `dgrep/examples/`

| # | Step | % | Lines |
|---|------|---|-------|
| 3.1 | `git rm -r dgrep/benchmarks` (10 files: 9 markdown result files + `test_external_repo.sh`; 610 lines). The script targets `./target/release/demongrep`, a binary that no longer exists | 0% | `dgrep/benchmarks/**` |
| 3.2 | `git rm -r dgrep/examples` (6 files, 1341 lines: `benchmark_models.rs`, `embedding_demo.rs`, `file_walker_demo.rs`, `grammar_demo.rs`, `semantic_demo.rs`, `vectordb_demo.rs`) | 0% | `dgrep/examples/**` |
| 3.3 | Drop `examples/**/*.rs` from the package `include` list so a publish no longer claims them | 0% | `dgrep/Cargo.toml:12` |
| 3.4 | Delete `dgrep/src/bench/mod.rs` (one comment line, no users) and its `pub mod bench;` declaration | 0% | `dgrep/src/bench/mod.rs:1`; `dgrep/src/lib.rs:4` |
| 3.5 | Delete `dgrep/test_incr/` — two 1-line stubs outside every cargo target | 0% | `dgrep/test_incr/main.rs:1`; `dgrep/test_incr/test.rs:1` |
| 3.6 | Remove the unused `criterion` dev-dependency (no `[[bench]]` target, no import anywhere) | 0% | `dgrep/Cargo.toml:83` |
| 3.7 | Run any cargo command to let it rewrite the lockfile, then confirm `demongrep`'s dep list lost `criterion` (do **not** `cargo update -w` here — that would bump unrelated crates and bury this change) | 0% | `Cargo.lock:940`; `Cargo.lock:752` (`criterion` package entry) |

- [x] **Stage 3 complete**
- Verifiable state: `cargo build --workspace` and `cargo test --workspace`
  pass; `cargo build --workspace --examples` builds nothing;
  `grep -rn "criterion\|benchmarks/\|examples/" dgrep/Cargo.toml` returns
  nothing; `Cargo.lock` no longer lists `criterion` under `demongrep`.

## Stage 4 — Remove dgrep MCP only

`server/` and `watch/` stay. Only the MCP module and the dependencies that
exist solely for it go.

| # | Step | % | Lines |
|---|------|---|-------|
| 4.1 | `git rm -r dgrep/src/mcp` (359 lines; `run_mcp_server` has no callers) | 0% | `dgrep/src/mcp/mod.rs:1-359` |
| 4.2 | Drop the MCP module declaration; **keep** the `server` and `watch` declarations at lines 19-23 untouched | 0% | `dgrep/src/lib.rs:13-14` |
| 4.3 | Delete the `mcp` feature and repoint `full` at `server` alone (`full = ["server"]`) so the umbrella feature still means "everything non-default" | 0% | `dgrep/Cargo.toml:90-91` |
| 4.4 | Keep the `server` feature exactly as it is — it is what will carry `serve()`/`FileWatcher` into a future `fila` command | 0% | `dgrep/Cargo.toml:89` |
| 4.5 | Delete `rmcp` and `schemars` (optional, MCP-only) and their `# Server`-adjacent comment grouping if it becomes misleading; **keep** `axum`, `tower`, `tower-http`, `notify`, `notify-debouncer-full` | 0% | `dgrep/Cargo.toml:79-80` |
| 4.6 | Regenerate the lockfile and confirm only `rmcp` and `schemars` leave `demongrep`'s dependency list | 0% | `Cargo.lock:956-957`; `Cargo.lock:3456` (`rmcp`), `Cargo.lock:3621` (`schemars`) |
| 4.7 | Fix the root README structure line, which claims mcp was "removed" while `dgrep/src/mcp/` still exists — after this stage the claim becomes true, so reword to say the MCP server was removed | 0% | `README.md:90` |

- [x] **Stage 4 complete**
- Verifiable state: `cargo build --workspace --features demongrep/server`
  succeeds, proving `server/` and `watch/` still compile after MCP is gone;
  `cargo build --workspace --features demongrep/full` succeeds with `full`
  meaning `server` only; `cargo clippy --workspace --all-targets` clean;
  `grep -rn "rmcp\|schemars" dgrep/Cargo.toml` returns nothing; `ls dgrep/src`
  still lists `server` and `watch`; `cargo tree -p demongrep` no longer
  resolves `rmcp` or `schemars` but still resolves `axum`, `tower`, and `notify`.

## Stage 5 — Close out the TODO and re-verify

| # | Step | % | Lines |
|---|------|---|-------|
| 5.1 | Strike the two trim bullets now that they are done | 0% | `CONTRIBUTING.md:61-62` |
| 5.2 | Rewrite CONTRIBUTING low item 1 to reflect that `server/` and `watch/` were deliberately kept: the work remaining is wiring `serve()`/`FileWatcher` to `fila` subcommands, not rebuilding them | 0% | `CONTRIBUTING.md:71` |
| 5.3 | Decide the `RUST_LOG` half of the old bullet: it is only listed as a tracked env var (`fila-cli/src/config.rs:52`) and documented for debugging (`dgrep/README.md:96-97`). Recommend keeping — it costs one line and is the only diagnostic lever | 0% | `fila-cli/src/config.rs:44-53`; `dgrep/README.md:93-98` |
| 5.4 | Note the dedup half of `CONTRIBUTING.md:62` as a separate, still-open item: `FileMetaStore::check_file` (`dgrep/src/cache/file_meta.rs:121-147`) and `VectorStore::check_file_needs_reindex` (`dgrep/src/vectordb/store.rs:535-561`) are byte-for-byte the same two-level mtime/size/hash check against two different backends. This plan does not touch it | 0% | `dgrep/src/cache/file_meta.rs:121`; `dgrep/src/vectordb/store.rs:535` |

- [x] **Stage 5 complete**
- Verifiable state: `CONTRIBUTING.md` no longer lists completed trim items;
  `cargo clippy --workspace --all-targets && cargo test --workspace` passes.

  Note: `cargo test --workspace` in the sandbox shows the known-expected 6
  `vectordb::store` LMDB/SysV-semaphore failures; everything else is green.
  Re-run outside the sandbox to fully close the plan.

---

## Verification (applies to every stage)

```sh
cargo clippy --workspace --all-targets
cargo test --workspace
# Stage 4 only: the default build does not compile server/ or watch/, so this
# is the sole check that they survive the MCP removal.
cargo build -p demongrep --features server
cargo tree -p demongrep --edges normal   # confirm dep removal
```

### Known-expected sandbox failures — do not treat as regressions

Tests needing network (model/weight downloads, `--features ml`) or LMDB SysV
semaphores fail inside the sandbox regardless of this plan. Run them outside the
sandbox before declaring a stage done.

### Net effect

| Area | Removed |
|---|---|
| `brahm/reports/` | 13 files, 2007 lines |
| `dgrep/benchmarks/` | 10 files, 610 lines |
| `dgrep/examples/` | 6 files, 1341 lines |
| `dgrep/src/mcp` | 1 file, 359 lines |
| `dgrep/{src/bench,test_incr}` | 3 files, 3 lines |
| Cargo deps | `rmcp`, `schemars`, `criterion` |

Kept deliberately: `dgrep/src/server/` (830 lines), `dgrep/src/watch/`
(389 lines), and the `server` feature, all still gated behind a non-default
feature flag.

`brahm/fixtures/` is relocated, not reduced: 49 files move to
`brahm/tests/fixtures/`.

---

## Risks / notes

- Stage 2 path edits are mechanical but span two crates. A missed reference
  fails loudly (`run_repository_analysis` returns "does not exist"), so a
  green `cargo test --workspace` is a real signal, not a formality.
- Stage 4.5 removes two optional deps that were never enabled by default
  (`default = []`), so no downstream build can break. The safety argument is
  narrower than it was for the server: only `run_mcp_server` is being removed,
  so re-run `grep -rn "run_mcp_server\|crate::mcp\|demongrep::mcp" --include="*.rs" .`
  immediately before Stage 4 to confirm nothing landed since this plan.
- **Verify the kept modules still build.** `server/` and `watch/` are not
  compiled by a default build, so a green `cargo test --workspace` says nothing
  about them. Stage 4 deletes code adjacent to their imports (`crate::database`,
  `crate::embed`, `crate::index`), so `cargo build -p demongrep --features server`
  is the only check that actually covers them — and it is the step most likely
  to be skipped.
- Keeping `server/` keeps `dgrep/src/server/mod.rs:25-48` and `:176-182`, which
  redefine `DatabaseEntry`, `DatabaseType`, and `CombinedStats` privately
  instead of reusing `crate::database`'s public equivalents (the server never
  imports `crate::database` — see `dgrep/src/server/mod.rs:17-23`). The
  duplicate `DatabaseType::name()` is never called. That duplication is
  pre-existing and out of scope here, but it is the first thing to collapse when
  `serve()` is wired into `fila`, and it should not be mistaken for something
  this plan introduced.
- Deleting `dgrep/examples` removes the only in-repo usage of
  `EmbeddingService::cache_stats()` (`dgrep/examples/embedding_demo.rs:124`,
  `vectordb_demo.rs:175`). The method stays; it is part of the public lib API
  and is covered by `dgrep/src/embed/cache.rs` unit tests.
- `dgrep/src/cache/mod.rs:10-84` (`EmbeddingCache`, moka-backed) is a second,
  unused embedding cache shadowed by `dgrep/src/embed/cache.rs`. Out of scope
  here, but it is the one remaining reason `moka` is a dependency — worth a
  follow-up bullet.
- Do not start Stage 4 before Stage 3: both edit `dgrep/Cargo.toml` and the
  lockfile, and doing them together makes a lockfile change harder to attribute.
- When `serve()` is eventually exposed through `fila`, decide whether it belongs
  behind a `fila`-side feature or becomes default. Carrying it as a
  non-default dgrep feature is fine for development, but a user who installs
  `fila` from crates.io will not get it unless the feature is wired through
  `fila-cli`'s own feature list — `fila-cli/Cargo.toml:17-18` currently depends
  on `demongrep` with no features enabled.