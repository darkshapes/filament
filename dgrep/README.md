---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: Local-first semantic search library for code
---

# dgrep

`dgrep` is a comprehensive local-first semantic search library for code featuring AST-aware chunking, hybrid vector search (vector similarity/bm25/rrf fusion), reranking, adjacent code capture, and high performance. It is a distilled version of the `dgrep` search package, a spiritual successor of `osgrep` and `mgrep`.

## Setup

Install prerequisites:

```sh
# (Ubuntu/Debian)
sudo apt-get update
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

# (Fedora/RHEL)
sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup
# MacOS
brew install protobuf openssl pkgconf rustup
```

Build from source:

```bash
git clone https://github.com/exdysa/dgrep.git
cd dgrep
```

NVIDIA CUDA support additionally requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

Opt in to a single hardware acceleration backend at build time

```bash
cargo build                       # CPU only
cargo build --features coreml     # Apple
cargo build --features cuda       # NVIDIA
cargo build --features rocm       # AMD
```

## Language Chunking Support

AST Aware

| Language   | Extensions                            |
| ---------- | ------------------------------------- |
| Rust       | `.rs`                                 |
| Python     | `.py`, `.pyw`, `.pyi`                 |
| JavaScript | `.js`, `.mjs`, `.cjs`                 |
| TypeScript | `.ts`, `.mts`, `.cts`, `.tsx`, `.jsx` |

Line-based

| Language | Extensions                        |
| -------- | --------------------------------- |
| Go       | `.go`                             |
| Java     | `.java`                           |
| C        | `.c`, `.h`                        |
| C++      | `.cpp`, `.cc`, `.cxx`, `.hpp`     |
| C#       | `.cs`                             |
| Ruby     | `.rb`, `.rake`                    |
| PHP      | `.php`                            |
| Swift    | `.swift`                          |
| Kotlin   | `.kt`, `.kts`                     |
| Shell    | `.sh`, `.bash`, `.zsh`            |
| Markdown | `.md`, `.markdown`, `.txt`        |
| JSON     | `.json`                           |
| YAML     | `.yaml`, `.yml`                   |
| TOML     | `.toml`                           |
| SQL      | `.sql`                            |
| HTML     | `.html`, `.htm`                   |
| CSS      | `.css`, `.scss`, `.sass`, `.less` |

# Component Libraries

- `tree-sitter`
- `fila-hash` (domain-separated BLAKE3 fingerprinting)
- `ort` ONNX Runtime (CPU-optimized)
- `arroy` for approximate nearest neighbor search
- `LMDB` for ACID transactions and persistence

- Query embedding → Vector search → BM25 search → RRF fusion → (Optional) Graph → (Optional) Reranking

## File Structure

```text
dgrep/
├── src/                        # Engine
└── tests/                      # Integration suites & Unit tests
```
