## Contributing

Thank you in advance!

### Expectations

Read [Code of Conduct](./CODE_OF_CONDUCT.md).
We reserve the right to be in/flexible about our rules.
Ask questions or suggest improvements to the Code in advance.
Do not participate until you find the Code acceptable.

Please be respectful!

### Code Assistance

Disclose and contain AI-generated comments, issues, and PR content within headings
or code blocks. All AI contributions should be simplified, and involve a human
who explains the implementation and relevance and can take responsibility for the
work. Do not respond to comments and questions by pasting raw or lightly reviewed
AI-generated text.

Be aware that contributions are likely to be rejected if they include:

- Fully autonomous submissions with no meaningful human involvement.
- Verbose automated code comments
- Generic documentation language or cliches
- Excessive code changes or code duplication
- Overly coupled code/no separation of concerns
- Dozens of .md files

If you need guidance for meeting this criteria feel free to contact us.

Let's have pride in what we make together!

### Instructions

Fork, then clone your new repo.

Validate inputs and external state early. Extract common logic, prefer simple solutions. Clear error messages.

Rust Tools:

```sh
cargo fmt
cargo check
cargo clippy

# Run all tests
cargo test --workspace

# Or run specific library tests
cd fila-cli && cargo test
```

Use simple and concise language - Explain Like I'm 5 (ELI5) - as much as possible.

### TODO

> [!IMPORTANT]
>
> Through 2026 it is safe to assume current usage of this software is zero. Resultingly, breaking changes, strong DRY enforcement, and deprecated code pruning practices are **important and desirable** until requirements are met.

high

- ~~brahm binary and dgrep binary should not publish alongside `fila`~~ (done, removed — `fila` is the only binary)
- ~~consolidate all file fingerprint hash to BLAKE3 standard used in `brahm` through new `fila-hash` crate~~ (done)
- ~~Merge shared deps into fila-core where possible~~ (done)
- ~~Move select configuration options to fila.toml~~ (done)
- ~~trim brahm- reports, fixtures, docker?~~ (done — fixtures moved to `brahm/tests/fixtures/`)
- ~~trim dgrep- benchmarks, examples, mcp, server, `RUST_LOG`?~~ (done — `server`/`watch` saved for later `RUST_LOG` kept for diagnostics)
- ~~dedup reindex check: `FileMetaStore::check_file` and `VectorStore::check_file_needs_reindex` are the same two-level mtime/size/hash check against two backends~~ (done — `FileMetaStore` and its JSON store deleted; `VectorStore::check_file_needs_reindex` is the single implementation)
- agent SKILL.md file instruct `fila` command usage OR consider CLI option
- prune `brahm/.dockerignore` and the inert fixture manifests/credentials listed in PLAN-trim.md stage 2b
- align tree-sitter support between brahm and dgrep
- collapse --expand into fila search, use --narrow to reduce hit count for lateral step after semantic search
- switch fastembed to rustic-ai/uni-xervo/ for gpu support and modern models
- find way to integrate 'calling' into library
- dgrep/src/server/mod.rs:25-48 and :176-182 privately redefine DatabaseEntry, DatabaseType, CombinedStats. Should reuse crate::database's public?
- DatabaseType::name() unused

med

- line-range → graph-node resolution has edge cases (multi-file symbols, generated code, macro expansion)
- dgrep's `output::set_quiet` is global (`dgrep/src/output.rs:11`); `fila-cli` must not depend on it. review this
- brahm reports are repo-level (summary), dgrep results are chunk-level, artifact must not blur which layer each
  field came from. `fila report` keeps the layers separate within one document. mind the drift
- Finish renaming`demongrep` to `dgrep`
- review anvil methodology for optimization ideas

low

1 - wire `serve()`/`FileWatcher` (already kept behind dgrep's `server` feature) into `fila` subcommands; decide feature pass-through vs default, and an idle-shutdown policy (e.g. auto shutdown after 15 min?)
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
