# ref:install

`filament` supports MacOS and Linux. Windows users should use Windows Subsystem for Linux.

```sh
# Prerequisites (Ubuntu/Debian)
sudo apt-get update
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

# Prerequisites (Fedora/RHEL)
sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup

# Linux NVIDIA CUDA support requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

# Prerequisites (MacOS), requires `xcode-select --install` and `homebrew`, .pkg at https://github.com/Homebrew/brew/releases/latest or https://brew.sh
brew install protobuf openssl pkgconf rustup
```

```
git clone https://github.com/darkshapes/filament
cd filament
cargo install just
just install        # `fila` standalone app will be in `~/.local/bin`
fila model init     # Download embedding model for vector search to `~/.cache/huggingface/hub`
```

```sh
just build                                          # CPU only, Apple
cargo build --workspace --release --features cuda   # NVIDIA hardware acceleration
cargo build --workspace --release --features rocm   # AMD hardware acceleration
cargo build --workspace --release --features coreml # Alternative hardware acceleration

fila model init                         # Download the default model (~24MB https://hf.co/Xenova/all-MiniLM-L6-v2)
fila model download minilm-l6-q         # Specify any model from `fila model show`
fila model download reranker-jina-turbo # Optional reranking model (~150MB https://hf.co/jinaai/jina-reranker-v1-turbo-en)
```

> [!NOTE]
> Repositories scanned by `filament` should gitignore `.fila.db` files and, optionally, commit a `.filaignore` with extra exclusion patterns.

More information at [CONFIG.md](../docs/CONFIG.md) and [FILA-TOML.md](../docs/FILA-TOML.md)
