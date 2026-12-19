# Filament `fila config` Plan

Goal: a `fila config` command group for managing filament configuration,
starting with a per-repo `fila.toml` that is **no longer brahm-only** — it
also carries dgrep's embedding-critical settings (`model`, `enrich`) so
embeddings cannot break unexpectedly from per-invocation flag drift.

Depends on: `PLAN-cli-consolidation.md` Stage 2 (which relocates the
`execute_init` logic into the brahm lib, CLI-free, ready for `fila config
init` to call).

State: **planning only — no code changed.** Do not execute without explicit command.

---

## Design decisions (settled)

- **No standalone `init` verb in fila-cli.** Config scaffolding lives under
  `fila config init`. `init` was misleading — no config file is a
  prerequisite for `index`/`report`.
- **Config file is `fila.toml`, project-wide.** Not `brahm.toml`. No
  legacy fallback: `brahm.toml` is dropped outright (pre-1.0; a fallback
  would leave dead-end code and comments for no benefit).
- **`model` and `enrich` migrate into `fila.toml`.** These change what gets
  embedded; a per-invocation flag that silently diverges between index runs
  corrupts the index. Config-file pinning makes the setting a recorded,
  repo-owned decision.
- **Precedence: CLI flag > `fila.toml` > built-in default**, resolved at the
  fila-cli boundary. dgrep and brahm libs stay flag/API-driven; fila-cli
  fills `IndexRequest`/`SearchRequest`/`ScanRequest` from the merged config.
- **Hand-editing TOML is the interface for now.** No `config set`. Acceptable
  until the final steps of this plan, where a better editing affordance may
  replace it.
- **Cache directories are out of scope.** They stay env-var-driven
  (`$FILAMENT_HOME`, `$FILAMENT_MODEL_CACHE`; `dgrep/src/paths.rs:31,50`).
  A future user-tier config (`$FILAMENT_HOME/config.toml`) may live under the
  same command group, but is a separate concern from repo config.

## Flag classification (what migrates, what stays per-invocation)

Dividing line: settings that change **what gets embedded/indexed** or
**retrieval behavior** → config; settings that change **this run's output**
→ stay flags.

Migrate to `fila.toml`:

| Key | Current flag | Rationale |
|-----|--------------|-----------|
| `index.model` | `fila index --model` / `fila search --model` | Model choice must match between index and search; pinning in the repo prevents drift |
| `index.enrich` | `fila index --enrich` | Changes embeddings; toggling silently requires re-index — must be recorded, not per-run |
| `search.max_results` | `fila search -m` | Sensible per-project default (monorepos want more) |
| `search.rerank` / `search.rerank_top` | `fila search --rerank/--rerank-top` | Quality/speed tradeoff tuned once per project |
| `search.rrf_k` | `fila search --rrf-k` | Retrieval tuning, stable per project |
| `search.vector_only` | `fila search --vector-only` | Retrieval mode, stable per project |

Stay per-invocation flags (presentation/transient):
`--format`, `--content`, `--scores`, `--compact`, `--per-file`,
`--filter-path`, `--dry-run`, `--path`, `--sync`, `--global`, `--no-index`,
`--output`, `--exclude`*, `--no-hash`, `--follow-symlinks`, `--config`.

\* `--exclude` remains a flag but its value **appends** to `scanner.exclude`
from `fila.toml` (existing merge behavior, `fila-cli/src/brahm.rs:114`).

---

## Stage 1 — Rename `brahm.toml` → `fila.toml` (clean break)

| # | Step | % | Lines |
|---|------|---|-------|
| 1.1 | Rename the config filename constant(s); update discovery paths | 0% | `brahm/src/config/mod.rs:144-162` |
| 1.2 | Update `.bak` fallback filename | 0% | `brahm/src/config/mod.rs:184` |
| 1.3 | Update doc comments and `--config` help text referencing `brahm.toml` | 0% | `brahm/src/config/mod.rs:3`, `fila-cli/src/main.rs:171`, `fila-cli/src/brahm.rs:24,52` |
| 1.4 | Update tests asserting the filename | 0% | `brahm/src/cli/handlers.rs` tests (moved in consolidation Stage 2.1), `brahm/src/config` tests |
| 1.5 | Bump `schema_version` `"2.0"` → `"3.0"` (breaking change marker) | 0% | `brahm/src/config/mod.rs:28-30` |

- [ ] **Stage 1 complete**
- Verifiable state: `cargo test --workspace` passes (except the 6 known
  sandbox failures); `grep -rn "brahm.toml" --include="*.rs"` returns nothing
  outside CHANGELOGs/reports; `cargo clippy --workspace --all-targets` clean.

## Stage 2 — Generalize the config type into a project config

`BrahmConfig` becomes the project-wide `fila.toml` schema. Keep brahm's
scanner fields where they are; add dgrep sections.

| # | Step | % | Lines |
|---|------|---|-------|
| 2.1 | Rename `BrahmConfig` → `FilaConfig` (or add a new `FilaConfig` in a neutral location — decide at implementation; brahm's `config` module is an awkward home for dgrep keys) | 0% | `brahm/src/config/mod.rs:14` |
| 2.2 | Add `#[serde(default)]` sections: `[index]` (`model: Option<String>`, `enrich: bool`) and `[search]` (`max_results`, `rerank`, `rerank_top`, `rrf_k`, `vector_only`) — every field defaulted so absent sections are valid | 0% | new |
| 2.3 | Keep `BrahmConfig` as a re-export or move scanner fields under `[scanner]` in the new type (existing layout already nests them) | 0% | `brahm/src/config/mod.rs:14-26` |
| 2.4 | Validation: reject unknown keys (`deny_unknown_fields`) so typos in `fila.toml` fail loudly instead of silently using defaults | 0% | `brahm/src/config/mod.rs:129-142` |
| 2.5 | Unit tests: parse a full `fila.toml` with all sections; parse a minimal file (scanner only); reject unknown key | 0% | new |

- [ ] **Stage 2 complete**
- Verifiable state: `cargo test` passes; a hand-written `fila.toml` with
  `[index] model = "..."` round-trips through load → `config show` → save.

## Stage 3 — `fila config` command group in fila-cli

| # | Step | % | Lines |
|---|------|---|-------|
| 3.1 | Add `Config(ConfigArgs)` variant to `Command` with `init` / `show` subcommands | 0% | `fila-cli/src/main.rs:38-53` |
| 3.2 | `config init`: call the lib-side init function from consolidation Stage 2.1, targeting `fila.toml`; keep exists/`--force` guard; support `--path` and `--force` | 0% | consolidation Stage 2.1 output |
| 3.3 | `config show [--path <repo>]`: print the effective merged config (defaults + `fila.toml` + relevant flags) with per-key source annotation (`default` / `fila.toml` / `flag`); `--format json` emits one machine-readable document | 0% | new |
| 3.4 | `config show` never writes files; `init` is the only writing action | 0% | — |

- [ ] **Stage 3 complete**
- Verifiable state: `fila config init` in a temp dir creates `fila.toml`;
  second run without `--force` fails; `fila config show` lists every key with
  its source; `fila config show --format json` is valid single-document JSON.

## Stage 4 — Wire config into `index` / `search` / `report` resolution

Merge point is fila-cli only; libs keep their current request APIs.

| # | Step | % | Lines |
|---|------|---|-------|
| 4.1 | `run_index`: resolve `model`/`enrich` as flag > `fila.toml` `[index]` > default; populate `IndexRequest` | 0% | `fila-cli/src/main.rs:338-354` |
| 4.2 | `run_search`/search path: resolve `max_results`, `rerank`, `rerank_top`, `rrf_k`, `vector_only` from `[search]`; flag overrides | 0% | `fila-cli/src/main.rs` search handling |
| 4.3 | `run_report`: unchanged behavior (scanner fields already flow through `ScanRequest`), but config now comes from `fila.toml` via Stage 1 rename | 0% | `fila-cli/src/main.rs:419-454` |
| 4.4 | Model-mismatch guard: at search time, warn (stderr; suppressed in json/quiet) when the index was built with a different model than config/flag specifies | 0% | new |
| 4.5 | Tests: flag-over-config precedence for `model`/`enrich`; search tuning keys from config; mismatch warning fires | 0% | new |

- [ ] **Stage 4 complete**
- Verifiable state: indexing twice with `--enrich` only via `fila.toml`
  produces identical embeddings; omitting the flag and the config key uses
  the default; `fila search` with a mismatched-model index warns on stderr.

## Stage 5 — Final polish (last steps; editing affordance)

Hand-editing TOML remains the interface until here.

| # | Step | % | Lines |
|---|------|---|-------|
| 5.1 | Decide editing affordance: (a) keep hand-editing + `config init --force` regeneration, (b) `config set <key> <value>` writing TOML, or (c) `config init` idempotent-merge of missing keys only. Prefer (c) — no set-command surface, no comment loss | 0% | — |
| 5.2 | Document the `fila.toml` schema (all keys, defaults, precedence) in README/`--help` | 0% | — |
| 5.3 | (Optional, separate concern) user-tier `$FILAMENT_HOME/config.toml` for cache dirs under the same group — only if repo-tier proves insufficient | 0% | `dgrep/src/paths.rs` |

- [ ] **Stage 5 complete**
- Verifiable state: chosen editing affordance implemented or consciously
  deferred with rationale recorded; schema documented.

---

## Verification (applies to every stage)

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

- `fila.toml` becomes a cross-tool file (brahm scanner + dgrep index/search).
  State this in the file's own header docs; ownership moves from brahm to
  fila-cli/filament-wide.
- `deny_unknown_fields` (Stage 2.4) is a hard break for anyone with a stale
  `brahm.toml`-era file — acceptable per the no-fallback decision, and the
  `schema_version` bump (Stage 1.5) makes the break discoverable.
- Model-mismatch guard (Stage 4.4) mitigates but cannot eliminate config
  drift; `config show` with source annotation is the debugging tool.
- Do not start this plan before consolidation Stage 2 lands: `config init`
  depends on the lib-side init function it produces.