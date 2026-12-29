---
language:
  - en
library_name: filament
license_name: blessing
description: Documentation guidelines and auto-generation
---

# `doc-gen`

`filament` documentation is partially generated from source code, code comments, and snippets. When docs drift from source, `verify-docs` and CI will fail.

Some files contain no source-generated content markers. This includes:

- AGENTS.md
- CODE_OF_CONDUCT.md
- CONTRIBUTING.md
- TODO.md
- WHY.md
- This Document

All other files are spliced at marked positions with snippets derived from source code. Hand-written files must never be edited between GENERATED markers. To regenerate content from source, run both steps:

```sh
just facts   # extract machine-derived facts from source,  writes `docs-gen/gen/generated.toml
just docs    # splice facts and snippets into the outputs, writes the composed outputs from generated.toml
```

Snippets are located in `docs-gen/ref/*.md` (first line `# ref:<id>`). Outputs are composed per `docs-gen/index.toml`

## Adding New Docs

Pure hand-written description should be in Markdown `.md` format and can be edited directly.

For a segment that mixes description with code facts:

1. Extract the facts:

If a sentence describes something the code decides, it should be in a fact extractor. Running:

```sh
cargo run -p docs-gen --bin gen-docs -- --facts --root .`
```

Will write `docs-gen/gen/generated.toml`. Check if the fact is already included.

2. Describe and explain context.

Write the description as a snippet in `docs-gen/ref/<name>.md`. Make the first line `# ref:<name>`.

3. Mark the fact target:

Insert injection markers on new lines:

```markdown
<!-- BEGIN GENERATED: <name> | Auto-generated snippet. Do not edit between markers. -->
<!-- END GENERATED: <name> | Auto-generated snippet. Do not edit between markers. -->
```

Where `<name>` is a snippet id (from `docs-gen/ref/`) or a fact key (from `generated.toml`).

4. Register the output in `docs-gen/index.toml`:

   ```toml
   [outputs.my-doc]
   path = "docs/EXAMPLE-DOC.md"
   snippet = ["example-description"]
   ```

5. Run `just facts && just docs` to splice everything together. `just verify-docs` enforces marker areas and freshness.

## Building A Fact Extractor

1. Write:

If the fact is not already inside `generated.toml`, a fact extractor module should be created in `docs-gen/src/facts_gen/` . Each module follows the same schema:

- `scan_text` accepts file content directly. This is what makes it unit-testable with fixtures.
- `render_table` produces the Markdown body (tables, headings — whatever the docs need).
- `render` entry point walks the source tree (a SCAN_DIRS const or a single file const like SCHEMA_RS), calls scan_text per file, and returns the rendered body.
- mod tests with `#[cfg(test)]` fixture strings covering the match and skip cases.

These are designed to skip undocumented/test-only items, dedupe deterministically (sort), escape pipes in table cells, and bound any recursion or depth.

2. Register:

Edit `docs-gen/src/facts_gen/mod.rs`:

```
pub mod my_fact;
// in generate_all():
facts.insert("my-fact".to_string(), my_fact::render(root)?);
```

3. Generate:

`just facts`

This rewrites `docs-gen/gen/generated.toml`. `just docs` then splices the my-fact key into any target with generate = ["my-fact"] markers.

4. Test:

`cargo test -p docs-gen, just facts docs && just verify-docs`

Commit the new `generated.toml`. `just test` creates a fresh `generated.toml`, splices docs with its contents, and runs the test suite. `just test-auto` runs tests on the docs without modifying them, ensuring they match the `toml` facts by using `verify-docs` to compare rendered outputs against committed files.

> [!WARNING]
> `test-auto` and `verify-docs` are **read-only** commands towards doc files and facts. Only `just facts`, `just docs`, and the recipes that chain them (`test`, `ci`) refresh documentation content. `ci-auto` — the post-push workflow — regenerates nothing.

## Docs Format

- YAML Frontmatter `language`, `library_name`, `license_name`, `description`.
- Second person
- Present tense
- Short, declarative sentences.
- Sentence case for headings and table cells.
- Markdown-style backticks on commands, flags, files, and keys.
- `sh` fenced blocks, one `#` comment per command.
- Tables over paragraphs. Prefer `Key | Type | Meaning` structures.
- `> [!NOTE]` and `> [!IMPORTANT]` callouts for warnings.
- Relative links between documents.
- No emoji, marketing adjectives
- Claims must not be inflated and supported by hard evidence

## Docs Risk Assessment

```
> [!NOTE]
> Background information folks should see, even when skimming.
> [!TIP]
> Cool shortcut, suggestion, a better way to do something.
> [!IMPORTANT]
> Task won't succeed without this knowledge.
> [!WARNING]
> Pay attention to avoid problems or silent failures.
> [!CAUTION]
> Risky or destructive.
```
