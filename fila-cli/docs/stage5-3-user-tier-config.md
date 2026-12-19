//! Design note for PLAN-fila-config.md Stage 5.3: why the user-tier
//! `$FILAMENT_HOME/config.toml` is deferred even under `index --global`.

# Stage 5.3 — user-tier config (`$FILAMENT_HOME/config.toml`): deferred

Status: consciously deferred (rationale recorded per the plan's verifiable
state). Revisit only if repo-tier config proves insufficient.

## What was evaluated

`index --global` writes the store to `<config_dir>/stores/<hash(repo)>` where
`config_dir` is `$FILAMENT_HOME` or `~/.config/fila` (`dgrep/src/paths.rs`).
The question was whether that flow needs a user-tier config file for cache
directories (state root, model cache), which today are env-var-driven only
(`FILAMENT_HOME`, `FILAMENT_MODEL_CACHE`, `HF_HOME`).

## Ramifications of adding one

1. **`index --global` does not need it.** The store path is derived from
   `paths::config_dir()` at call time; every consumer (index, search
   discovery, `clear`) resolves it the same way. A config file consulted only
   for `--global` runs would be invisible to plain `fila search`, which also
   discovers global stores — so the setting would have to be global anyway,
   which is exactly what the env vars already are.

2. **Layering cost.** A user-tier file inserts a fourth precedence tier
   (user config < repo config < env? or env < user config?) between
   `dgrep::paths` (which has no config-loading ability — it is the leaf that
   `fila-cli`, `brahm`, and `dgrep` all depend on) and the env vars. Making
   `paths::config_dir()`/`model_cache_dir()` read a TOML file would either
   invert the dependency (paths → a config parser) or move resolution into
   every caller. The env-var mechanism exists precisely to keep this leaf
   dependency-free.

3. **Drift risk is the opposite of the repo-tier case.** The repo-tier config
   pins settings that must not drift *within a repo*. User-tier settings drift
   *across* repos by design (one machine, many projects); env vars are the
   established, scriptable mechanism for that (`FILAMENT_HOME` for CI, per
   the README).

4. **No insufficiency observed.** `config show` already reports every env var
   and both resolved cache dirs (`state_root`, `model_cache`) with sources,
   which covers the debugging story. Nothing in Stage 4's wiring surfaced a
   repo-tier limitation that a user-tier file would fix.

## Decision

Keep cache directories env-var-driven. No `config.toml` under
`$FILAMENT_HOME`. If a future need emerges (e.g. persistent per-user model
preference), the right shape is a `fila config --user` view over the same
env vars first — a file only if env vars prove insufficient for scripting.