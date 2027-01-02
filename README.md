 <!-- CAUTION
> Document includes source-code generated content. Edit snippets in
> `docs-gen/ref/`. Regenerate with `just docs`.
-->

<div align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_dark_clear.png">
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_light_clear.png">
  <img alt="An elegant, recursive filigree" src="https://raw.githubusercontent.com/darkshapes/entity-statement/refs/heads/main/png/filament/fila_red_dark_clear.png" width="50%">
</picture></div>

**`filament`** makes code easier to search. Quickly reveal dependencies and find relevant symbols directly from the command line. Leave autonomous `grep`/`read`/`sed` probing behind. By building a hybrid graph and semantic vector store of a codebase, `filament` provides a tool driven by natural language that handles retrieval efficiency, performance and accuracy in a format suitable for manual and automated use. It does not a require network connection, does not report telemetry or analytics, does not rely on an MCP server, and is harness agnostic.

More project rationale and details: [WHY.md](docs/WHY.md)

## Install

![Linux](https://darkshapes.org/img/linux.svg)<sup> shell</sup>
![MacOS](https://darkshapes.org/img/macos.svg)<sup> Terminal</sup>

Automated assistants can use the `fila` [SKILL.md](filament/SKILL.md) to install:

```sh
mkdir -p ~/.agents/skills/filament  # global installation
curl -fsSL https://raw.githubusercontent.com/darkshapes/filament/refs/heads/main/filament/SKILL.md -o ~/.agents/skills/filament/SKILL.md
```

If `git clone filament` has been run:

```
cp filament/SKILL.md ~/.agents/skills/filament/SKILL.md
```

Detailed manual installation:

<!-- BEGIN GENERATED: install-short | Auto-generated snippet. Do not edit between markers. -->

`filament` runs on MacOS and Linux (Windows via WSL)

Use your package manager (pacman, brew, rpm, apt, etc) to install `protobuf`, `rustup`, OpenSSL

```
git clone https://github.com/darkshapes/filament
cd filament
cargo install just  # `just` command for build scripts
just install        # `fila` standalone app will be in `~/.local/bin`
fila model init     # Download embedding model for vector search to `~/.cache/huggingface/hub`
```

<!-- END GENERATED: install-short | Auto-generated snippet. Do not edit between markers. -->

## Usage

[USAGE.md](docs/USAGE.md)<br>
[CLI.md](docs/CLI.md)

## Components

File structure:

```text
filament/
├── dgrep/        # Distilled vector search and embedding database library.
├── docs/         # Specific configuration details and settings descriptions
├── docs-gen/     # Documentation splicing and generation from code
├── fila-cli/     # `fila` command line interface
├── fila-hash/    # Domain-separated BLAKE3 hash fingerprinting
├── fila-syntax/  # Tree-sitter, grammars, AST parsing, tree helpers
├── grahm/        # Distilled graphing and repo analysis library
├── README.md     # <--  you are here

```

External dependencies:

- Rust 2021, min ver `1.80`
- `tree-sitter 0.25` (only via `fila-syntax`)
- `petgraph 0.8.3`
- `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`
- `arroy` approximate nearest neighbor search
- `LMDB` for ACID transactions and persistence

## Supported languages:

<!-- BEGIN GENERATED: languages | Auto-generated snippet. Do not edit between markers. -->

AST aware

| Language         | Extensions                                   | vector | graph |
| ---------------- | -------------------------------------------- | ------ | ----- |
| Rust             | `.rs`                                        | yes    | yes   |
| JavaScript       | `.js`, `.mjs`, `.cjs`, `.jsx`                | yes    | yes   |
| TypeScript       | `.ts`, `.mts`, `.cts`                        | yes    | yes   |
| TypeScript (TSX) | `.tsx`                                       | yes    | yes   |
| Python           | `.py`, `.pyi`                                | yes    | yes   |
| Go               | `.go`                                        | yes    | yes   |
| Java             | `.java`                                      | yes    | yes   |
| C                | `.c`, `.h`                                   | yes    | yes   |
| C++              | `.cpp`, `.cc`, `.cxx`, `.hpp`, `.hh`, `.hxx` | yes    | yes   |
| C#               | `.cs`                                        | yes    | no    |
| Ruby             | `.rb`, `.rake`                               | yes    | no    |
| PHP              | `.php`                                       | yes    | no    |
| Shell            | `.sh`, `.bash`, `.zsh`                       | yes    | no    |

Line-based search indexes without a grammar

| Language                      | Extensions                                               |
| ----------------------------- | -------------------------------------------------------- |
| Swift                         | `.swift`                                                 |
| Kotlin                        | `.kt`, `.kts`                                            |
| Markdown                      | `.md`, `.markdown`, `.txt`                               |
| JSON                          | `.json`                                                  |
| YAML                          | `.yaml`, `.yml`                                          |
| TOML                          | `.toml`                                                  |
| SQL                           | `.sql`                                                   |
| HTML                          | `.html`, `.htm`                                          |
| CSS                           | `.css`, `.scss`, `.sass`, `.less`                        |
| <!-- END GENERATED: languages | Auto-generated snippet. Do not edit between markers. --> |

## Development

[CONTRIBUTING.md](CONTRIBUTING.md)<br>
[TODO.md](/docs/TODO.md)

## Assistance Disclosure

Code assisted using:

- https://hf.co/ggml-org/Qwen4-35B-A3B-GGUF (local)
- https://hf.co/ggml-org/NVIDIA-Nemotron-3.5-Super-VL-120B-A12B-GGUF (local)

## Acknowledgements

- https://github.com/yxanul/demongrep basis for dgrep library
- https://github.com/DDharm007/brahm basis for grahm library
- https://github.com/Mirrowel/Anvil/ project basis
