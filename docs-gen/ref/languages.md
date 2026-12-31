# ref:languages

AST aware

| Language         | Extensions                                   | vector | graph |
| ---------------- | -------------------------------------------- | ------ | ----- |
| Rust             | `.rs`                                        | yes    | yes   |
| Python           | `.py`, `.pyi`                                | yes    | yes   |
| JavaScript       | `.js`, `.mjs`, `.cjs`, `.jsx`                | yes    | yes   |
| TypeScript       | `.ts`, `.mts`, `.cts`                        | yes    | yes   |
| TypeScript (TSX) | `.tsx`                                       | yes    | yes   |
| Go               | `.go`                                        | yes    | yes   |
| Java             | `.java`                                      | yes    | yes   |
| C                | `.c`, `.h`                                   | yes    | yes   |
| C++              | `.cpp`, `.cc`, `.cxx`, `.hpp`, `.hh`, `.hxx` | yes    | yes   |
| C#               | `.cs`                                        | yes    | no    |
| Ruby             | `.rb`, `.rake`                               | yes    | no    |
| PHP              | `.php`                                       | yes    | no    |
| Shell            | `.sh`, `.bash`, `.zsh`                       | yes    | no    |

Line-based

| Language | Extensions                        |
| -------- | --------------------------------- |
| Swift    | `.swift`                          |
| Kotlin   | `.kt`, `.kts`                     |
| Markdown | `.md`, `.markdown`, `.txt`        |
| JSON     | `.json`                           |
| YAML     | `.yaml`, `.yml`                   |
| TOML     | `.toml`                           |
| SQL      | `.sql`                            |
| HTML     | `.html`, `.htm`                   |
| CSS      | `.css`, `.scss`, `.sass`, `.less` |

Line-based languages are indexed and searched but have no tree-sitter grammar;
chunks fall back to line splitting.
