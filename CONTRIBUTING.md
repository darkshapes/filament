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
