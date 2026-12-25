# ref:install-short

`filament` builds on MacOS and Linux (Windows via WSL)

Use package manager of choice to install `protobuf`, `rustup`, OpenSSL

```
git clone https://github.com/darkshapes/filament
cd filament
cargo build --workspace --release    # optionally add`--features coreml|cuda|rocm` for hardware acceleration
fila model init                      # download the default embedding model

```
