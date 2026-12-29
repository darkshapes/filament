# Default recipe: list available commands.
_default:
    @just --list

# Accelerators accepted by `build` and `regen`; mutually exclusive cargo features.
_acc := "cpu cuda rocm coreml"

# Reject any accelerator outside `_acc`.
[private]
accel_check feat:
    @bash -c 'case " {{_acc}} " in (*" {{feat}} "*) ;; *) echo "unknown accelerator: {{feat}} (expected {{_acc}})" >&2; exit 2 ;; esac'

# Build the `fila` standalone release. Accelerator is optional and mutually exclusive:
# `just build [cpu|cuda|rocm|coreml]`, default 'cpu'.
[group('build')]
build feat='cpu': clean
    #!/usr/bin/env bash
    set -euo pipefail
    just accel_check "{{feat}}"
    cargo run -p docs-gen --bin gen-docs -- --root {{justfile_directory()}}
    feature=
    [ "{{feat}}" = cpu ] || feature="--features {{feat}}"
    cargo build --workspace --release $feature

# Regenerate all documentation files.
[group('build')]
docs:
    cargo run -p docs-gen --bin gen-docs -- --root {{justfile_directory()}}

# Build release and install the `fila` binary into ~/.local/bin.
[group('build')]
install:
    install -Dm755 target/release/fila $HOME/.local/bin/fila

# Run CI, build `fila` with/without acceleration, install to `~/.local/bin.`
[group('build')]
regen feat='cpu':
    @just accel_check "{{feat}}" || exit 2
    just ci
    just build "{{feat}}"
    just install

# Format the workspace.
[group('check')]
fmt:
    cargo fmt --all

# Lint the workspace.
[group('check')]
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Clear old build artifacts.
[group('check')]
clean:
    -rm -rf target

# Run all workspace tests with backtracing.
[group('test')]
test-auto:
    RUST_BACKTRACE=full cargo test --workspace

# Regenerate facts and docs, then run all workspace tests with backtracing.
[group('test')]
test: clean
    cargo run -p docs-gen --bin gen-docs -- --facts --root {{justfile_directory()}}
    just docs
    RUST_BACKTRACE=full cargo test --workspace

# Interactive CI check: doc-gen, fmt, clippy, test, verify-ci, verify-docs
[group('test')]
ci: clean docs fmt clippy test verify-cli verify-docs

# Full CI check with interactive tests
[group('test')]
ci-full: ci verify-model

# Automated CI, skip interactive, model d/l, doc-gen: fmt, clippy, test, verify-docs
[group('test')]
ci-auto: fmt clippy test-auto verify-docs

# Verify LMDB index build/erase/recreate and confirmation.
[group('test')]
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

# Verify committed documentation outputs match generated output.
[group('test')]
verify-docs:
    cargo run -p docs-gen --bin gen-docs -- --check --root {{justfile_directory()}}

# Verify model build/erase/recreate and confirmation.
[group('test')]
verify-model:
    cargo build -p fila-cli
    BIN="$PWD/target/debug/fila" && \
    echo "== model init downloads default model ==" && \
    "$BIN" model init && \
    echo "== model init --force redownloads ==" && \
    "$BIN" model init --force && \
    echo "PASS: model download paths verified"
