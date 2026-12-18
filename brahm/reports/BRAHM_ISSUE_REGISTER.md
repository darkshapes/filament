# BRAHM Stage 07 — Issue Register

**Audit Date:** 2026-11-27 | **Baseline Commit:** `1c012c9` | **Machine-Readable Ledger:** [BRAHM_ISSUE_REGISTER.json](./BRAHM_ISSUE_REGISTER.json)

> **Note:** This register documents issues found and fixed when BRAHM included Stages 03–06 (decoy, deception, integration, monitoring). The current codebase is reduced to Stages 01–02 only. Issues `ISSUE-001` through `ISSUE-009` reference subsystems and files that have been removed (`src/monitoring/`, `src/deception/`, `src/integration/`). They are preserved here as historical audit evidence.

| ID | Severity | Subsystem | Affected File(s) | Status | Verification |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `ISSUE-001` | Critical | Integrity Verification & CLI | `src/main.rs`, `src/integration/input.rs` | Fixed and verified | (historical; subsystem removed) |
| `ISSUE-002` | High | Scanner & Hasher | `src/scanner/engine.rs`, `src/analysis/hasher.rs` | Fixed and verified | `tests/milestone07_stage02_validation.rs` (symlink handling) |
| `ISSUE-003` | High | Installer & Monitoring Telemetry | `src/integration/installer.rs`, `src/main.rs`, `src/cli/mod.rs` | Fixed and verified | (historical; subsystem removed) |
| `ISSUE-004` | Medium | CLI State Directory Alignment | `src/cli/mod.rs`, `src/main.rs` | Documented known workflow convention | (historical; subsystem removed) |
| `ISSUE-005` | Medium | Stage 02 Code Intelligence | `src/structure/datamodels.rs`, `src/structure/routes.rs` | Fixed and verified | `tests/milestone04_stage02_structure.rs` |
| `ISSUE-006` | Medium | Monitoring HTTP API & CORS | `src/monitoring/api.rs` | Fixed and verified | (historical; `src/monitoring/` removed) |
| `ISSUE-007` | Low | Decoy Artifact Cleanup | `src/deception/decoy/registry.rs` | Fixed and verified | (historical; `src/deception/` removed) |
| `ISSUE-008` | Low | Documentation & CLI Apply UX | `README.md`, `src/cli/mod.rs`, `src/integration/installer.rs` | Fixed and verified (GUI omitted per owner) | (historical; `brahm apply` removed) |
| `ISSUE-009` | Informational | Windows Path Formatting | `src/analysis/aggregator.rs`, `src/deception/mirror.rs` | Documented known platform behavior | `tests/milestone07_stage02_validation.rs` |

---

## Detailed Issue Entries

Entries are preserved as historical audit evidence. Affected files and verification tests referencing removed subsystems (`src/monitoring/`, `src/deception/`, `src/integration/`) no longer exist in the Stages 01–02 codebase.

- `ISSUE-001`–`ISSUE-003`, `ISSUE-006`–`ISSUE-008`: Refer to removed Stages 03–06 subsystems (monitoring, deception, integration). Historical only.
- `ISSUE-002`: Symlink boundary & hasher guards. Still relevant to Stage 01 scanner (`src/scanner/engine.rs`).
- `ISSUE-005`: `schema.sql` DDL & Express middleware route handler parsing. Still relevant to Stage 02 (`src/structure/routes.rs`, `src/structure/datamodels.rs`).
- `ISSUE-009`: Windows `\\?\` canonical display prefixes. Still relevant to Stage 01 (`src/analysis/aggregator.rs`).
