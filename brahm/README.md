# brahm

`brahm` is a local-first deterministic code intelligence system for CLI written purely in Rust and notably absent of LLM/AI runtime dependencies. This crate isolates the structural and cryptographic read-only scanner components, which produce deterministic architecture, symbol, dependency, and route intelligence. The countermeasures of the original crate have been decoupled and will live in another repository.

The software analyzes a production repository with BLAKE3 attestation of read-only state, producing a deterministic structural baseline that can be shared for review without exposing runtime behavior or execution semantics.

```mermaid
flowchart LR
    U["User Repository (Read-Only Source)"] -->|"brahm scan <path>"| S1["Stage 01: Scanner & BLAKE3 Baseline"]
    S1 -->|"Repository Report + Baseline Seal"| S2["Stage 02: Tree-sitter AST, Symbols & Architecture"]
    S2 -->|"Architecture + Symbol + Dependency Reports"| Out["Audit Artifacts (JSON / Markdown / Terminal)"]
```

| Stage        | Subsystem           | Verified Capabilities                                                                                                                                                                                                                                                                  |
| :----------- | :------------------ | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Stage 01** | Repository Analyzer | Recursive filesystem scanner, 25+ language detection, framework/manifest checks, sensitive file protection (`.env`, `.pem`, `id_rsa`), BLAKE3 hashing, JSON/MD/terminal reports.                                                                                                       |
| **Stage 02** | Code Intelligence   | Tree-sitter `0.25` AST parsing (Rust, TypeScript/JavaScript, Python, Go, Java, C/C++), BLAKE3 symbol indexing, dependency/cycle detection, REST routes (`Express` incl. middleware, Next.js, FastAPI/Flask, Axum, Actix, Gin, Spring), SQL DDL schemas, `petgraph` DAG + blast radius. |

## Setup

```sh
git clone https://github.com/exdysa/DDharm007-brahm.git
cd DDharm007-brahm

cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release
```

Optionally, use Docker:

```sh
docker build -t brahm https://github.com/exdysa/DDharm007-brahm.git
docker run --rm -v "$(pwd):/work" brahm scan /work --format all
```

Standalone compiles to the `target/release/` subfolder.

## Usage

-- to be decided --

## Component Libraries

- Rust Edition 2021, MSRV `1.80`
- `tree-sitter 0.25`, `petgraph 0.8.3`
- `fila-hash` (domain-separated BLAKE3 fingerprinting)
- `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`

## Content Fingerprinting

All content hashes use the workspace's single fingerprinting scheme, `fila-hash`
(domain-separated streaming BLAKE3, 64-char hex). File integrity fingerprints live in the
`fila:file:v1:` domain — the same domain and digest as `demongrep`'s incremental-index
hashes, so both tools agree on a file's fingerprint — while symbol IDs use `fila:sym:v1:`.
`brahm` never hashes directly; it delegates to `fila-hash`.

## File Structure

```text
brahm/
├── src/                        # Engine & CLI
├── tests/                      # Integration suites & Unit tests
├── demo/                       # Demonstration fixtures
├── experiments/                # Controlled experiment workspaces
├── reports/                    # Issue Register, E2E Validation, Rating & Scorecard
├── scripts/                    # Clean-environment reproduction script
└── docs/                       # Architecture, CLI Reference, Security Model
```
