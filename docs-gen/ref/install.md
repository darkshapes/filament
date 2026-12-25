# ref:install

`filament` supports MacOS and Linux. Windows users should use Windows Subsystem for Linux.

1. Check the existence of these prerequisites; their installation may require permission.

```sh
# (Ubuntu/Debian)
sudo apt-get update
sudo apt-get install -y build-essential protobuf-compiler libssl-dev pkg-config rustup

# (Fedora/RHEL)
sudo dnf install -y gcc protobuf-compiler openssl-devel pkg-config rustup

# MacOS, requires `homebrew`, .pkg at https://github.com/Homebrew/brew/releases/latest
brew install protobuf openssl pkgconf rustup
```

NVIDIA CUDA support additionally requires [cuDNN 9.x](https://docs.nvidia.com/deeplearning/cudnn/installation/latest/linux.html#installing-the-cudnn-backend-packages-on-linux)

2. Clone and build with one hardware acceleration option.

```sh
git clone https://github.com/darkshapes/filament
cd filament
cargo build                                         # CPU only. Recommended for sandboxed environments
cargo build --workspace --release --features coreml # Apple
cargo build --workspace --release --features cuda   # NVIDIA
cargo build --workspace --release --features rocm   # AMD
```

`fila` standalone app will be in `/target/release`

3. Download the embedding model (~24MB). **Commands fail without cached models**:

```sh
fila model init                   # download the default model
fila model download minilm-l6-q   # specify any model from `fila model show`
```

Optionally, download the reranking model (~150MB):

```sh
fila model download reranker-jina-turbo # default
```

**Only `fila model init` and `fila model download` connect online.** Commands will fail if models are not downloaded.

Though its faster and more reliable to use `fila model`, the model repositories can also be found here:

- [Xenova/all-MiniLM-L6-v2](https://huggingface.co/Xenova/all-MiniLM-L6-v2)
- [jinaai/jina-reranker-v1-turbo-en](https://huggingface.co/jinaai/jina-reranker-v1-turbo-en)

If sandboxed access blocks downloading, point the cache at a pre-existing directory with `HF_HOME`, or at a writable cache with `FILAMENT_MODEL_CACHE`; see [CONFIG.md](../docs/CONFIG.md) for the environment variables.

> [!NOTE]
> Repositories scanned by `filament` should gitignore `.fila.db` files and, optionally, commit a `.filaignore` with extra exclusion patterns.

See [CONFIG.md#Storage Defaults](../docs/CONFIG.md#Storage%20Defaults) for expected model location

More information at [CONFIG.md](../docs/CONFIG.md) and [FILA-TOML.md](../docs/FILA-TOML.md)