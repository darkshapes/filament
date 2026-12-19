# demongrep

`demongrep` is a comprehensive local-first semantic search for code featuring AST-aware chunking, hybrid vector search (vector similarity/bm25/rrf fusion), reranking, adjacent code capture, and high performance. It is a library crate; the user-facing CLI is `fila` (`fila-cli`) in the filament workspace.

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

Build from source (from the filament workspace root):

```bash
git clone https://github.com/exdysa/filament.git
cd filament

cargo build --release --locked -p fila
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

---

# Component Libraries

- tree-sitter
- ONNX Runtime (CPU-optimized)
- arroy for approximate nearest neighbor search
- LMDB for ACID transactions and persistence
- fila-hash (domain-separated BLAKE3 fingerprinting)

## Content Fingerprinting

All content hashes use the workspace's single fingerprinting scheme, `fila-hash`
(domain-separated streaming BLAKE3, 64-char hex). Incremental-index file hashes live in
the `fila:file:v1:` domain — the same domain and digest as `brahm`'s file integrity
fingerprints — chunk hashes (dedup, metadata) use `fila:chunk:v1:`, and global store
directory names are derived from `fila:store:v1:`. `demongrep` never hashes directly;
it delegates to `fila-hash`.

- Query embedding → Vector search → BM25 search → RRF fusion → (Optional) Graph → (Optional) Reranking

---

## Development

```sh
cargo fmt
cargo clippy
cargo test
```

Debug environment

```bash
RUST_LOG=demongrep=debug fila search "query"
RUST_LOG=demongrep::embed=trace fila index
```
