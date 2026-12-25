---
language:
  - en
library_name: filament
license_name: MPL-2.0 + Commons Clause 1.0
description: How to contribute to filament
---

## Contributing

Thank you in advance!

### Expectations

Read [Code of Conduct](./CODE_OF_CONDUCT.md).
We reserve the right to be in/flexible about our rules.
Ask questions or suggest improvements to the Code in advance.
Do not participate until you find the Code acceptable.

Please be respectful!

> [!IMPORTANT]
>
> Through 2026 it is safe to assume current usage of this software is zero. Resultingly, breaking changes, strong DRY enforcement, and deprecated code pruning practices are **important and desirable** until requirements are met.

### Code Assistance

Human commentary must explain the implementation and relevance of AI-assisted
contributions. Discretely diclose and simplify AI-generated comments, issues,
and PR content using headings or code blocks. Do not respond to comments and
questions with lightly reviewed AI-generated text. Be aware that contributions
are likely to be rejected if they include:

- Fully autonomous submissions with no meaningful human involvement.
- Excessive code changes, code duplication, or code laundering
- Overly coupled code with no separation of concerns
- Verbose automated code comments
- Documentation cliches
- Dozens of .md files

Feel free to contact us for guidance on meeting this criteria in `issues` or on our [discord](https://discord.gg/CsCSKmx3q2)

Let's have pride in what we make together!

### Instructions

Fork, then clone your new repo.

Validate inputs and external state early. Extract common logic, prefer simple solutions. Clear error messages.

Rust Commands:

```sh
# Test everything
cargo test --workspace

# Or individually
cargo fmt
cargo check
cargo clippy

# Or run specific library tests
cd fila-cli && cargo test
```

Optional [just](https://github.com/casey/just) Commands:

```sh
cargo install just
# List all command options
just

# Run all tests
just test        # cargo test --workspace

# All checks at once
just ci
```

Keep the project license information in the header of `fila-...` Rust files

- `// SPDX-License-Identifier: MPL-2.0 AND LicenseRef-Commons-Clause-License-Condition-1.0`

Use simple and concise language - Explain Like I'm 5 (ELI5) - as much as possible.

### Generated Documentation System

`filament` documentation is generated from source code, code comments, and fragmented writing.
When docs drift from source, `just docs-check` and CI will fail.

Documentation fragments are located in `docs-gen/ref/*.md` (first line
`# ref:<id>`). Running `just docs` regenerates from source. Outputs are composed
per `docs-gen/index.toml` (full `include`, `generate` fact sections, or `fragment`
marker regions). hand-written files are never edited between generated markers, and
AGENTS, CODE_OF_CONDUCT, TODO, WHY, and this file contain no source-generated content.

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
