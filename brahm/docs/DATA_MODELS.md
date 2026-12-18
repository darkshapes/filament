# BRAHM Unified Data Models Reference

All models serialize deterministically with `serde` and `serde_json` and enforce versioned schemas across Stages 01–02.

## Core Cross-Stage Entities

| Entity | Crate Path | Stage | Description |
|---|---|---|---|
| `RepositoryReport` | `brahm::models` | 01 | Complete inventory, language stats, frameworks, BLAKE3 hashes |
| `ArchitectureReport` | `brahm::architecture` | 02 | Pattern, layers, entry points, API routes, ORM models, hotspots, facts vs inferences |
| `ArchitectureGraph` / `GraphExport` | `brahm::graph` | 02 | `petgraph` DiGraph & serializable vertex/edge topology |
| `Symbol` / `SymbolIndex` | `brahm::symbols` | 02 | Deterministic BLAKE3 symbol IDs, spans, visibility, signatures |
