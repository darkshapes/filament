# ref:install-short

`filament` runs on MacOS and Linux (Windows via WSL)

Use your package manager (pacman, brew, rpm, apt, etc) to install `protobuf`, `rustup`, OpenSSL

```
git clone https://github.com/darkshapes/filament
cd filament
cargo install just  # `just` command for build scripts
just install        # `fila` standalone app will be in `~/.local/bin`
fila model init     # Download embedding model for vector search to `~/.cache/huggingface/hub`
```
