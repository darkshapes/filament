# BRAHM System Architecture Specification (Stages 01–02)

## 1. End-to-End Architecture

BRAHM (Blind Reverse-engineering & Adversarial Honeypot Mechanism) is a pure Rust deterministic cybersecurity framework structured as a two-stage modular pipeline:

```mermaid
flowchart TD
    CLI["CLI Command Layer (Clap)"] --> S1["Stage 01: Repository Scanner & BLAKE3 Hasher"]
    S1 --> S2["Stage 02: Tree-sitter AST, Symbols, Dependencies & Petgraph Engine"]
```

---

## 2. Stage Subsystems & Specifications

- **Stage 01 — Repository Analyzer:** [`STAGE_01.md`](STAGE_01.md) — Recursive traversal (`src/scanner/`), language/framework detection (`src/detection/`), file classification (`src/classification/`), BLAKE3 hashing (`src/analysis/`).
- **Stage 02 — Code Intelligence & Architecture Mapping:** [`STAGE_02.md`](STAGE_02.md) — [`PARSER_ARCHITECTURE.md`](PARSER_ARCHITECTURE.md), [`SYMBOL_EXTRACTION.md`](SYMBOL_EXTRACTION.md), [`DEPENDENCY_ANALYSIS.md`](DEPENDENCY_ANALYSIS.md), [`ARCHITECTURE_GRAPH.md`](ARCHITECTURE_GRAPH.md), [`LANGUAGE_SUPPORT.md`](LANGUAGE_SUPPORT.md).

---

## 3. Cross-Cutting Reference Docs
- [`SECURITY_MODEL.md`](SECURITY_MODEL.md)
- [`DATA_MODELS.md`](DATA_MODELS.md)
- [`CLI_REFERENCE.md`](CLI_REFERENCE.md)
- [`CONFIGURATION.md`](CONFIGURATION.md)
- [`INSTALLATION.md`](INSTALLATION.md)
- [`TROUBLESHOOTING.md`](TROUBLESHOOTING.md)
