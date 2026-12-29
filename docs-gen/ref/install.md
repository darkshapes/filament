# ref:install

`filament` supports MacOS and Linux. Windows users should use Windows Subsystem for Linux.

```sh
sudo apt-get update # Prerequisites (Ubuntu/Debian)
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup   # Prerequisites (Fedora/RHEL)

# Linux NVIDIA CUDA support requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

brew install protobuf openssl pkgconf rustup # Prerequisites (MacOS), `xcode-select --install`,  `homebrew` at https://brew.sh

git clone https://github.com/darkshapes/filament
cd filament
cargo install just
just install        # `fila` standalone app will be in `~/.local/bin`
fila model init     # Download embedding model for vector search to `~/.cache/huggingface/hub`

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
