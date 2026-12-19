## Contributing

Thank you in advance!

### Expectations

Read [Code of Conduct](./CODE_OF_CONDUCT.md).
We reserve the right to be in/flexible about our rules.
Ask questions or suggest improvements to the Code in advance.
Do not participate until you find the Code acceptable.
Please be respectful!

### Instructions

Fork, then clone your new repo.

Validate inputs and external state early. Extract common logic, prefer simple solutions. Clear error messages.

Rust Tools:

```sh
cargo check
cargo clippy

# Run all tests
cargo test --workspace

# Or run specific library tests
cd fila-cli && cargo test
```

Use simple and concise language - Explain Like I'm 5 (ELI5) - as much as possible.

### Code Assistance

Be aware that PRs are likely to be rejected if they include:

- Verbose automated code comments
- Generic documentation language or cliches
- Excessive code changes
- Unnecessary code duplication
- Overly coupled code/no separation of concerns
- Dozens of .md files

If you need guidance for these issues feel free to ask us for advice and reference material.

Let's have pride in what we make together!

### TODO

> [!IMPORTANT]
>
> It is safe to assume current usage of this software is zero. Resultingly, Breaking changes, strong DRY enforcement, and deprecated code pruning practices are **important and desirable** until requirements are met.

high

- ~~brahm binary and dgrep binary should not publish alongside `fila`~~ (done: both binaries are gated behind the `bin` feature)
- consolidate all file fingerprint hash to BLAKE3 standard used in `brahm` through new `fila-hash` crate
- Deduplicate reindex logic (`FileMetaStore::check_file` vs `VectorStore::check_file_needs_reindex`)
- merge shared deps into fila-core where possible
- trim brahm- reports, fixtures, docker, clap? cli?
- trim dgrep- benchmarks, examples, mcp, insecure http server thing, `RUST_LOG` ? clap? cli?
- agent SKILL.md file instruct `fila` command usage
- collapse --expand into fila search, use --narrow to reduce hit count for lateral step after semantic search
- Move configuration/environment options to ~/.config/fila/filament.toml
- Finish renaming`demongrep` to `dgrep`
- switch fastembed to rustic-ai/uni-xervo/ for gpu support and modern models
- review anvil methodology for ideas

low
1 - collapse --watch update server launch at index/search time? auto shutdown after 15 min?
2 - tree sitter expansion: go, java, c#, php, ruby,swift, kotlin
3 - color search results, html server highlighting?
4 - parallelize embedding, `rayon`, thread pool, batching `DEMONGREP_BATCH_SIZE,
5 - database self maintenance, vector re-indexing, drop orphan chunks

### Random Dev Notes

Rebuild binary:

```sh
rm -rf target && \
rm ~/.local/bin/fila && \
cargo build --workspace --release && \mess
ln target/release/fila ~/.local/bin/fila
```

`fila` is the only executable that ships. The `brahm` and `demongrep` binaries
are gated behind their `bin` features (off by default), so the workspace build
emits only `fila`. To build a standalone dev binary:

cargo build -p brahm --features brahm/bin --release
cargo build -p demongrep --features demongrep/bin --release

Does enriched indexing (2.4) invalidate existing dgrep indexes? (Likely yes — needs an
index version bump; confirm `PREFIX_VERSION`-style mechanism in `dgrep/src/embed`.)

- line-range → graph-node resolution has edge cases (multi-file symbols, generated code, macro expansion)
- dgrep's `output::set_quiet` is process-global (`dgrep/src/output.rs:11`); `fila-cli` must not depend on it
- brahm reports are repo-level, dgrep results are chunk-level, artifact (2.5) must not blur which layer each
  field came from. `fila report` keeps the layers separate within one document
  (`summary` = repo-level, `index` = store-level).

### Query & Document Prefixes

Some retrieval models are trained with task prefixes and lose accuracy without them. demongrep adds them automatically:

| Models                                                                            | Query prefix                                                | Document prefix     |
| --------------------------------------------------------------------------------- | ----------------------------------------------------------- | ------------------- |
| Nomic (`nomic-v1`, `nomic-v1.5`, `nomic-v1.5-q`), ModernBERT (`modernbert-large`) | `search_query: `                                            | `search_document: ` |
| E5 (`e5-multilingual`)                                                            | `query: `                                                   | `passage: `         |
| BGE (`bge-*`), MxBai (`mxbai-large`)                                              | `Represent this sentence for searching relevant passages: ` | _(none)_            |
| MiniLM, Jina Code                                                                 | _(none)_                                                    | _(none)_            |

If you built a Nomic, E5 or ModernBERT index before prefixes were added, `demongrep search` will warn you. Run `demongrep index --force` to rebuild it.
