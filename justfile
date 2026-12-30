# Default recipe: list available commands.
_default:
    @just --list

# Accelerators accepted by `build` and `regen`; mutually exclusive cargo features.
_acc := "cpu cuda rocm coreml webgpu"

# Reject any accelerator outside `_acc`.
[private]
accel_check feat:
    @bash -c 'case " {{_acc}} " in (*" {{feat}} "*) ;; *) echo "unknown accelerator: {{feat}} (expected {{_acc}})" >&2; exit 2 ;; esac'

# Build `fila` standalone, acceleration options [cpu|cuda|rocm|coreml]`, default 'cpu'.
[group('build')]
build feat='cpu':
    #!/usr/bin/env bash
    set -euo pipefail
    just accel_check "{{feat}}"
    feature=
    [ "{{feat}}" = cpu ] || feature="--features {{feat}}"
    cargo build --release $feature

# Extract machine-derived facts from source into docs-gen/gen/generated.toml.
[group('build')]
facts:
    cargo run --release -p docs-gen --bin gen-docs -- --facts --root {{justfile_directory()}}

# Compose documentation files from facts and docs-gen/ref snippets.
[group('build')]
docs:
    cargo run --release -p docs-gen --bin gen-docs -- --root {{justfile_directory()}}

# Build release and install the `fila` binary into ~/.local/bin.
[group('build')]
install:
    install -Dm755 target/release/fila $HOME/.local/bin/fila

# Run CI, build `fila` with/without acceleration, install to `~/.local/bin.`
[group('build')]
regen feat='cpu':
    @just accel_check "{{feat}}" || exit 2
    just ci
    just install

# Format the workspace.
[group('check')]
fmt:
    cargo fmt --all

# Lint the workspace.
[group('check')]
lint:
    cargo clippy --release --all-targets -- -D warnings

# Clear old build artifacts.
[group('check')]
clean:
    -rm -rf target

# Run all workspace tests with backtracing.
[group('test')]
test:
    RUST_BACKTRACE=full cargo test --release

# Interactive CI check: regenerate facts and docs, then verify everything (except model d/l).
[group('test')]
ci: lint
    RUSTC_WRAPPER=clippy-driver cargo run --release -p docs-gen --bin gen-docs -- --facts --root {{justfile_directory()}}
    RUSTC_WRAPPER=clippy-driver cargo run --release -p docs-gen --bin gen-docs -- --root {{justfile_directory()}}
    RUSTC_WRAPPER=clippy-driver cargo build --release
    RUSTC_WRAPPER=clippy-driver RUST_BACKTRACE=full cargo test --release
    just fmt
    just verify-cli
    RUSTC_WRAPPER=clippy-driver cargo run --release -p docs-gen --bin gen-docs -- --check --root {{justfile_directory()}}

# Full CI check with interactive tests and model d/l.
[group('test')]
ci-full: ci verify-model

# Automated CI, light testing. Skips interactive checks, model d/l, doc-gen run of `just regen`, `just ci`, or `just ci-full`
[group('test')]
ci-auto: fmt lint
    RUSTC_WRAPPER=clippy-driver RUST_BACKTRACE=full cargo test --release
    RUSTC_WRAPPER=clippy-driver cargo run --release -p docs-gen --bin gen-docs -- --check --root {{justfile_directory()}}


# Verify LMDB index build/erase/recreate and confirmation.
[group('test')]
verify-cli:
    ROOT="$PWD" && \
    T=$(mktemp -d) && \
    mkdir -p "$T/repo/src" && \
    printf 'pub fn hello() -> u32 { 42 }\n' > "$T/repo/src/a.rs" && \
    printf '[index]\nmodel = "minilm-l6-q"\n' > "$T/repo/fila.toml" && \
    cd "$T/repo" && \
    BIN="$ROOT/target/release/fila" && \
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
    cargo run --release -p docs-gen --bin gen-docs -- --check --root {{justfile_directory()}}

# Verify model build/erase/recreate and confirmation.
[group('test')]
verify-model:
    BIN="$PWD/target/release/fila" && \
    echo "== model init downloads default model ==" && \
    "$BIN" model init && \
    echo "== model init --force redownloads ==" && \
    "$BIN" model init --force && \
    echo "PASS: model download paths verified"
