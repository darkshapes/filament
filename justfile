# Default recipe: list available commands.
_default:
    @just --list

# Format the workspace.
[group('development')]
fmt:
    cargo fmt --all

# Lint the workspace.
[group('development')]
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Clean build artifacts.
[group('development')]
clean:
    rm -rf target

# Run all workspace tests with backtracing.
[group('development')]
test: clean
    RUST_BACKTRACE=full cargo test --workspace

# Full CI check: fmt, clippy, test.
[group('development')]
ci: fmt clippy test

# Build release
[group('development')]
build:
    cargo build --workspace --release

# Build release and install the fila binary into ~/.local/bin.
[group('development')]
install: clean build
    install -Dm755 target/release/fila $HOME/.local/bin/fila

# Verify LMDB index build/erase/recreate and confirmation.
[group('manual-tests')]
verify-cli:
    cargo build -p fila-cli
    ROOT="$PWD" && \
    T=$(mktemp -d) && \
    mkdir -p "$T/repo/src" && \
    printf 'pub fn hello() -> u32 { 42 }\n' > "$T/repo/src/a.rs" && \
    printf '[index]\nmodel = "minilm-l6-q"\n' > "$T/repo/fila.toml" && \
    cd "$T/repo" && \
    BIN="$ROOT/target/debug/fila" && \
    echo "== 1. fresh init builds the index ==" && \
    "$BIN" index init -f json && \
    test -d .fila.db && echo "PASS: db created" && \
    echo "== 2. interactive wipe: answer y, expect wipe + rebuild ==" && \
    "$BIN" index init --force && \
    echo "== 3. interactive cancel: answer n, expect 'wipe cancelled' ==" && \
    (! "$BIN" index init --force) && \
    test -d .fila.db && echo "PASS: cancel left the db intact" && \
    echo "PASS: interactive wipe verified"

# Verify model build/erase/recreate and confirmation.
[group('manual-tests')]
verify-model:
    cargo build -p fila-cli
    BIN="$PWD/target/debug/fila" && \
    echo "== model init downloads default model ==" && \
    "$BIN" model init && \
    echo "== model init --force redownloads ==" && \
    "$BIN" model init --force && \
    echo "PASS: model download paths verified"
