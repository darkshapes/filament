---
language:
  - en
library_name: filament
license_name: blessing
description: Deterministic repository graph analysis library for filament
---

# grahm

`grahm` (Graph Repository Analyzer & Hierarchy Monitor) is a local-first deterministic code intelligence library written purely in Rust and notably absent of ML runtime dependencies. It performs repository analysis, software architecture mapping, and integrity fingerprinting that produces graphs of architecture, symbol, dependency, calls, and route intelligence.

It has been distilled from the GRAHM (Blind Reverse-engineering & Adversarial Honeypot Mechanism) cybersecurity suite Stages 01-02. This crate isolates the structural and cryptographic read-only scanner components. The Stage 03-07 cybersecurity countermeasures of the original crate have been removed.

The software analyzes a production repository with BLAKE3 attestation of read-only state, producing a structural baseline that can be shared for review. Though it is designed not to expose runtime behavior or execution semantics, the capability is of a lower priority for this library.

```mermaid
flowchart LR
    U["User Repository (Read-Only Source)"] -->|"`fila-cli`"| S1["Stage 01: Scanner & BLAKE3 Baseline"]
    S1 -->|"repository report, baseline seal"| S2["Stage 02: Tree-sitter AST, Symbols & Architecture"]
    S2 -->|"architecture/symbol/dependency reports"| Out["Aaudit Artifacts (JSON / Markdown / Terminal)"]
```

| Stage        | Subsystem           | Verified Capabilities                                                                                                                                                                                                                                                                  |
| :----------- | :------------------ | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Stage 01** | Repository Analyzer | Recursive filesystem scanner, 25+ language detection, framework/manifest checks, sensitive file protection (`.env`, `.pem`, `id_rsa`), BLAKE3 hashing, JSON/MD/terminal reports.                                                                                                       |
| **Stage 02** | Code Intelligence   | Tree-sitter `0.25` AST parsing (Rust, TypeScript/JavaScript, Python, Go, Java, C/C++), BLAKE3 symbol indexing, dependency/cycle detection, REST routes (`Express` incl. middleware, Next.js, FastAPI/Flask, Axum, Actix, Gin, Spring), SQL DDL schemas, `petgraph` DAG + blast radius. |

## Setup

Build from source:

```bash
git clone https://github.com/exdysa/grahm.git
cd grahm
cargo build
```

## Component Libraries

- Rust Edition 2021, MSRV `1.80`
- `tree-sitter 0.25`, `petgraph 0.8.3`
- `fila-hash` (domain-separated BLAKE3 fingerprinting)
- `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`

## File Structure

```text
grahm/
├── src/                        # Engine
└── tests/                      # Integration suites & Unit tests
```

```

```
