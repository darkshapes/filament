---
language:
  - en
library_name: filament
license_name: blessing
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
cargo install just  # Install
just                # List all command options
just test           # Run all tests via `cargo test --workspace`
just ci             # All checks at once
just regen          # Check and rebuild everything
```

Keep the project license information in the header of `fila-...` Rust files

- `// SPDX-License-Identifier: blessing`

Use simple and concise language - Explain Like I'm 5 (ELI5) - as much as possible.

See repo Kanban or TODO list in [TODO.md](docs/TODO.md)
