# BRAHM Stage 07 — End-to-End & Failure-Path Validation Report

**Validation Date:** 2026-11-27  
**Executable Verified:** `target/release/brahm.exe` (`brahm 0.1.0`)  
**Test Environment:** Isolated temporary workspace containing a representative TypeScript/Express/SQLite API and `.env` credential fixture.  
**Test Suite Gate:** `cargo test` passed **137 / 137** tests; `cargo clippy --all-targets --all-features -- -D warnings` passed with 0 warnings.

> **Note:** This report documents validation performed when BRAHM included Stages 03–06 (decoy, deception, integration, monitoring). The current codebase is reduced to Stages 01–02 only (pure static analysis). Steps referencing `brahm apply`, `brahm decoy`, `brahm deception`, `brahm monitor`, `brahm agent run`, `brahm events`, `brahm sessions`, `brahm integrity check`, and `brahm reports` describe functionality removed in the Stages 01–02 reduction.

---

## 1. End-to-End CLI Pipeline Validation (Stages 01–02 Steps)

The following steps remain valid in the current Stages 01–02 codebase:

| Step | Operation | Measured Time | Exit | Verified Observed Outcome |
| :--- | :--- | ---: | ---: | :--- |
| `E2E-01` | `brahm --version` | 1242 ms | 0 | Printed `brahm 0.1.0`. |
| `E2E-02` | `brahm init <repo>` | 211 ms | 0 | Created `brahm.toml` cleanly inside sample target. |
| `E2E-03` | `brahm scan <repo> --format all` | 159 ms | 0 | Detected 5 files, 3 dirs, Node.js (`package.json` confirmed), JSON + Markdown reports generated. |
| `E2E-04` | `brahm arch <repo> --format all` | 178 ms | 0 | Classified `REST API / Backend Service (High)`, parsed AST, 1 entry point, `GET /api/items`, 1 SQL table, DAG graph (5 nodes, 4 edges), exported JSON/MD artifacts. |

Steps `E2E-05` through `E2E-20` referenced removed Stages 03–06 functionality (`brahm apply`, `brahm decoy`, `brahm deception`, `brahm monitor`, `brahm agent run`, `brahm events`, `brahm sessions`, `brahm integrity check`, `brahm reports`) and are no longer applicable.

---

## 2. Failure-Path & Security-Boundary Validations (Stages 01–02 Steps)

The following failure-path validations remain valid:

| Case | Scenario Tested | Measured Time | Exit | Enforced Safety Behavior |
| :--- | :--- | ---: | ---: | :--- |
| `FAIL-01` | Scan nonexistent directory | 156 ms | 1 | Returned `Invalid path` error cleanly without creating artifacts. |
| `FAIL-02` | Scan regular file instead of directory | 164 ms | 1 | Rejected file target requiring directory root. |
| `FAIL-03` | `brahm init` overwrite without `--force` | 167 ms | 1 | Preserved existing `brahm.toml` and aborted safely. |

Cases `FAIL-04` through `FAIL-13` referenced removed Stages 03–06 functionality and are no longer applicable.

---

## 3. Issues Uncovered & Resolved During E2E Execution

1. `tracing_subscriber` previously wrote `INFO` diagnostics to `stdout` instead of `stderr`, mixing log text into `--json` stdout streams (`src/main.rs` fixed via `.with_writer(std::io::stderr)`).
2. `brahm arch` CLI parsing verified across all route formats (Express, Next.js, FastAPI/Flask, Axum, Actix, Gin, Spring).
