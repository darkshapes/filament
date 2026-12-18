# BRAHM Configuration Reference (`brahm.toml`)

`BrahmConfig` (`src/config/mod.rs`) loads TOML configuration deterministically with `#[serde(default)]` so Stage 01 `brahm.toml` files remain valid across upgrades. Updates via `BrahmConfig::backup_and_save` create `brahm.toml.bak` automatically before writing.

## Full `brahm.toml` Example

```toml
schema_version = "2.0"

[scanner]
follow_symlinks = false
max_file_size_mb = 100
calculate_hashes = true

[scanner.exclusions]
directories = [".git", "node_modules", "target", "dist", "build", ".next", "__pycache__", ".venv", "venv"]
files = [".DS_Store", "Thumbs.db"]
extensions = ["tmp", "swp", "bak"]
```

## Credentials & Secrets Handling

- Never place API tokens or credentials in `brahm.toml`.
- GitHub authentication relies on existing OS `git` credential helpers with `GIT_TERMINAL_PROMPT=0` when cloning private repositories.
