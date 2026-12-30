# Default recipe: list available commands.
_default:
    @just --list

# Accelerators accepted by `build` and `regen`; mutually exclusive dgrep cargo
# features. `cpu` means no extra feature.
_acc := "cpu cuda rocm coreml"

# Map accelerator name to cargo feature flag ('' for cpu).
[private]
_feat_flag feat:
    @bash -c '[ "{{feat}}" = cpu ] || echo "--features {{feat}}"'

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
    cargo run --release -p docs-gen --bin gen-docs -- --root {{justfile_directory()}}
    feature=
    [ "{{feat}}" = cpu ] || feature="--features {{feat}}"
    cargo build --workspace --release $feature

# Extract machine-derived facts from source into docs-gen/gen/generated.toml.
[group('build')]
facts:
    cargo run --release --all-targets  -p docs-gen --bin gen-docs -- --facts --root {{justfile_directory()}}

# Compose documentation files from facts and docs-gen/ref snippets.
[group('build')]
docs:
    cargo run --release -p docs-gen --bin gen-docs -- --root {{justfile_directory()}}

# Build release and install the `fila` binary into ~/.local/bin.
[group('build')]
install:
    install -Dm755 target/release/fila $HOME/.local/bin/fila

# Fresh CI pass, build `fila` with/without acceleration, install to ~/.local/bin.
[group('build')]
regen feat='cpu':
    @just accel_check "{{feat}}" || exit 2
    just ci "{{feat}}"
    just build "{{feat}}"
    just install

# Build everything once with clippy as rustc wrapper so later cargo commands
# (test, clippy, run) reuse the artifacts instead of recompiling. Carries the
# same accelerator feature as every later step.
[group('build')]
build-clippy feat='cpu':
    RUSTC_WRAPPER=clippy-driver cargo build --workspace --release --all-targets $(just _feat_flag "{{feat}}")

# Format the workspace.
[group('check')]
fmt:
    cargo fmt --all

# Lint the workspace.
[group('check')]
clippy:
    cargo clippy --workspace --release --all-targets -- -D warnings

# Clear old build artifacts.
[group('check')]
clean:
    -rm -rf target

# Run all workspace tests with backtracing. Wrapper keeps artifacts shared
# with `build-clippy`/`clippy` so tests don't recompile.
[group('test')]
test-auto feat='cpu':
    RUST_BACKTRACE=full RUSTC_WRAPPER=clippy-driver cargo test --workspace --release $(just _feat_flag "{{feat}}")

# Regenerate facts and docs, then run all workspace tests with backtracing.
[group('test')]
test feat='cpu':
    RUST_BACKTRACE=full RUSTC_WRAPPER=clippy-driver cargo test --workspace --release $(just _feat_flag "{{feat}}")

# Interactive CI check: clean, regenerate facts/docs, build once with clippy
# wrapper, then lint, test and verify. `feat` flows into every cargo step.
[group('test')]
ci feat='cpu':
    @just accel_check "{{feat}}" || exit 2
    just clean
    just fmt
    just facts
    just docs
    just build-clippy "{{feat}}"
    RUSTC_WRAPPER=clippy-driver cargo clippy --workspace --release --all-targets $(just _feat_flag "{{feat}}") -- -D warnings
    just test "{{feat}}"
    just verify-cli "{{feat}}"
    just verify-docs

# Full CI check with interactive tests
[group('test')]
ci-full feat='cpu':
    @just ci "{{feat}}"
    @just verify-model "{{feat}}"

# Automated CI, skip interactive, model d/l, doc-gen: fmt, clippy, test, verify-docs
[group('test')]
ci-auto: fmt clippy test-auto verify-docs

# Verify LMDB index build/erase/recreate and confirmation.
[group('test')]
verify-cli feat='cpu':
    cargo build --release -p fila-cli $(just _feat_flag "{{feat}}")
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
verify-model feat='cpu':
    cargo build --release -p fila-cli $(just _feat_flag "{{feat}}")
    BIN="$PWD/target/release/fila" && \
    echo "== model init downloads default model ==" && \
    "$BIN" model init && \
    echo "== model init --force redownloads ==" && \
    "$BIN" model init --force && \
    echo "PASS: model download paths verified"
