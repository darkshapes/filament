# Default recipe: list available commands.
default:
    @just --list

# Format the workspace.
fmt:
    cargo fmt --all

# Lint the workspace.
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Run all workspace tests. LMDB tests may fail in sandboxes (bwrap/seatbelt)
# that block mmap/file locking; rerun `just test` outside the sandbox if so.
test:
    cargo test --workspace

# Full CI check: fmt, clippy, test.
ci: fmt clippy test

# Clean build artifacts.
clean:
    rm -rf target

# Build release and install the fila binary into ~/.local/bin.
install: clean
    cargo build --workspace --release
    install -Dm755 target/release/fila ~/.local/bin/fila