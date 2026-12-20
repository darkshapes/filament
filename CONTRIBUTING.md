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
> It is safe to assume current usage of this software is zero. Resultingly, breaking changes, strong DRY enforcement, and deprecated code pruning practices are **important and desirable** until requirements are met.

high

- ~~brahm binary and dgrep binary should not publish alongside `fila`~~ (done, removed — `fila` is the only binary)
- ~~consolidate all file fingerprint hash to BLAKE3 standard used in `brahm` through new `fila-hash` crate~~ (done)
- ~~Merge shared deps into fila-core where possible~~ (done)
- ~~Move select configuration options to fila.toml~~ (done)
- ~~trim brahm- reports, fixtures, docker?~~ (done — reports deleted, fixtures moved to `brahm/tests/fixtures/`; further fixture prune recorded in PLAN-trim.md stage 2b)
- ~~trim dgrep- benchmarks, examples, mcp, server, `RUST_LOG`?~~ (done — benchmarks, examples, MCP, `bench` stub, and `test_incr` removed; `server`/`watch` deliberately kept behind the `server` feature; `RUST_LOG` kept as the only diagnostic lever)
- dedup reindex check: `FileMetaStore::check_file` (dgrep/src/cache/file_meta.rs) and `VectorStore::check_file_needs_reindex` (dgrep/src/vectordb/store.rs) are the same two-level mtime/size/hash check against two backends
- prune `brahm/.dockerignore` and the inert fixture manifests/credentials listed in PLAN-trim.md stage 2b
- agent SKILL.md file instruct `fila` command usage
- align tree-sitter suppport between brahm and dgrep
- collapse --expand into fila search, use --narrow to reduce hit count for lateral step after semantic search
- dgrep/src/server/mod.rs:25-48 and :176-182 privately redefine DatabaseEntry, DatabaseType, CombinedStats. Should reuse crate::database's public?
- DatabaseType::name() unused
- Finish renaming`demongrep` to `dgrep`
- switch fastembed to rustic-ai/uni-xervo/ for gpu support and modern models
- review anvil methodology for ideas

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

`fila` is the only executable in the workspace; `brahm` and `demongrep` are
library crates.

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

If you built a Nomic, E5 or ModernBERT index before prefixes were added, `fila search` will warn you. Run `fila index` to rebuild it.

//! Design note why the user-tier
//! `$FILAMENT_HOME/config.toml` is deferred even under `index --global`.

# user-tier config (`$FILAMENT_HOME/config.toml`): deferred

Status: consciously deferred (rationale recorded per the plan's verifiable
state). Revisit only if repo-tier config proves insufficient.

## What was evaluated

`index --global` writes the store to `<config_dir>/stores/<hash(repo)>` where
`config_dir` is `$FILAMENT_HOME` or `~/.config/fila` (`dgrep/src/paths.rs`).
The question was whether that flow needs a user-tier config file for cache
directories (state root, model cache), which today are env-var-driven only
(`FILAMENT_HOME`, `FILAMENT_MODEL_CACHE`, `HF_HOME`).

## Ramifications of adding one

1. **`index --global` does not need it.** The store path is derived from
   `paths::config_dir()` at call time; every consumer (index, search
   discovery, `clear`) resolves it the same way. A config file consulted only
   for `--global` runs would be invisible to plain `fila search`, which also
   discovers global stores — so the setting would have to be global anyway,
   which is exactly what the env vars already are.

2. **Layering cost.** A user-tier file inserts a fourth precedence tier
   (user config < repo config < env? or env < user config?) between
   `dgrep::paths` (which has no config-loading ability — it is the leaf that
   `fila-cli`, `brahm`, and `dgrep` all depend on) and the env vars. Making
   `paths::config_dir()`/`model_cache_dir()` read a TOML file would either
   invert the dependency (paths → a config parser) or move resolution into
   every caller. The env-var mechanism exists precisely to keep this leaf
   dependency-free.

3. **Drift risk is the opposite of the repo-tier case.** The repo-tier config
   pins settings that must not drift _within a repo_. User-tier settings drift
   _across_ repos by design (one machine, many projects); env vars are the
   established, scriptable mechanism for that (`FILAMENT_HOME` for CI, per
   the README).

4. **No insufficiency observed.** `config show` already reports every env var
   and both resolved cache dirs (`state_root`, `model_cache`) with sources,
   which covers the debugging story. Nothing in Stage 4's wiring surfaced a
   repo-tier limitation that a user-tier file would fix.

## Decision

Keep cache directories env-var-driven. No `config.toml` under
`$FILAMENT_HOME`. If a future need emerges (e.g. persistent per-user model
preference), the right shape is a `fila config --user` view over the same
env vars first — a file only if env vars prove insufficient for scripting.
