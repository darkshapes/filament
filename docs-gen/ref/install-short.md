# ref:install-short

`filament` builds on MacOS and Linux (Windows via WSL):

use package manager of choice to install `protobuf`, `rustup`, OpenSSL

```
cargo build --workspace --release    # optionally add`--features coreml|cuda|rocm` for hardware acceleration
fila model init                      # download the default embedding model

[filament/SKILL.md](../filament/SKILL.md#installation).
```
