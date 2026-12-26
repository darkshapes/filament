//! Batch-size resolution for `FastEmbedder`: `DGREP_BATCH_SIZE` env >
//! `fila.toml` `[index] batching_size` > RAM-adaptive equation.
//!
//! The sizing equation is pure (unit-tested without sysinfo); only
//! [`available_memory_mb`] touches the OS.

/// Fixed batch size override (invalid or zero values warn and fall through).
/// Precedence: `DGREP_BATCH_SIZE` env > `fila.toml` `[index] batching_size` >
/// RAM-adaptive equation (model dimensions and available memory).
pub const BATCH_SIZE_ENV: &str = "DGREP_BATCH_SIZE";

/// Knobs for batch-size resolution, from `fila.toml` `[index]` or defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchTuning {
    /// Fixed batch size from `fila.toml batching_size`; `None` uses adaptive.
    pub batching_size: Option<usize>,
    /// Lower clamp of the adaptive equation.
    pub adaptive_batch_min: usize,
    /// Multiplier on `adaptive_batch_min` per doubling of available memory.
    pub adaptive_batch_factor: usize,
}

impl Default for BatchTuning {
    fn default() -> Self {
        Self {
            batching_size: None,
            adaptive_batch_min: 64,
            adaptive_batch_factor: 2,
        }
    }
}

/// Where a resolved batch size came from, for logging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchSource {
    /// Valid `DGREP_BATCH_SIZE` env value.
    Env,
    /// `fila.toml` `[index] batching_size`.
    Config,
    /// RAM-adaptive equation (or its no-memory fallback).
    Adaptive,
}

impl std::fmt::Display for BatchSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Env => BATCH_SIZE_ENV,
            Self::Config => "fila.toml",
            Self::Adaptive => "adaptive",
        };
        f.write_str(name)
    }
}

/// Resolved batch size and its origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchPlan {
    pub size: usize,
    pub source: BatchSource,
}

/// Resolve the batch size: `DGREP_BATCH_SIZE` env > `tuning.batching_size` >
/// adaptive equation. Invalid or zero env values warn and fall through.
pub fn resolve_batch_plan(
    tuning: &BatchTuning,
    dims: usize,
    env_val: Option<&str>,
    available_mb: Option<u64>,
) -> BatchPlan {
    if let Some(plan) = fixed_from_env(env_val) {
        return plan;
    }
    if let Some(size) = tuning.batching_size {
        return BatchPlan {
            size,
            source: BatchSource::Config,
        };
    }
    BatchPlan {
        size: adaptive_batch_size(tuning, dims, available_mb),
        source: BatchSource::Adaptive,
    }
}

/// A valid env override, or `None` after warning on an invalid/zero value.
fn fixed_from_env(env_val: Option<&str>) -> Option<BatchPlan> {
    let raw = env_val?;
    match raw.trim().parse::<usize>() {
        Ok(size @ 1..) => Some(BatchPlan {
            size,
            source: BatchSource::Env,
        }),
        _ => {
            tracing::warn!(
                "ignoring invalid {BATCH_SIZE_ENV}={raw:?}; using fila.toml or adaptive size"
            );
            None
        }
    }
}

/// `min * factor * floor(log2(available_mb / (dims * 4)))` clamped to
/// `[min, max(512, min * factor)]`. `available_mb: None` uses `min * factor`.
pub fn adaptive_batch_size(tuning: &BatchTuning, dims: usize, available_mb: Option<u64>) -> usize {
    let min = tuning.adaptive_batch_min.max(1);
    let factor = tuning.adaptive_batch_factor.max(1);
    let hard_max = 512.max(min.saturating_mul(factor));
    let Some(mb) = available_mb else {
        return min.saturating_mul(factor);
    };
    let bytes_per_text = (dims.max(1) as u64) * 4;
    let ratio = mb / bytes_per_text;
    // floor(log2(ratio)) clamped to >= 1: degenerate memory (ratio < 1) yields
    // the base size (min * factor), never zero or a panic.
    let scale = ratio.max(2).ilog2() as usize;
    let scaled = min.saturating_mul(factor).saturating_mul(scale);
    scaled.clamp(min, hard_max)
}

/// Available system memory in MB, or `None` when the OS cannot be queried.
pub fn available_memory_mb() -> Option<u64> {
    let Ok(mut sys) = sysinfo::System::new() else {
        return None;
    };
    sys.refresh_memory();
    let bytes = sys.available_memory();
    (bytes > 0).then_some(bytes / (1024 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULTS: BatchTuning = BatchTuning {
        batching_size: None,
        adaptive_batch_min: 64,
        adaptive_batch_factor: 2,
    };

    #[test]
    fn env_beats_config_beats_adaptive() {
        let tuning = BatchTuning {
            batching_size: Some(300),
            ..DEFAULTS
        };
        // 128 GB, 384 dims: the adaptive value differs from both fixed values.
        let adaptive = adaptive_batch_size(&tuning, 384, Some(131_072));
        assert_ne!(adaptive, 300);
        assert_ne!(adaptive, 128);

        let plan = resolve_batch_plan(&tuning, 384, Some("128"), Some(131_072));
        assert_eq!(
            plan,
            BatchPlan {
                size: 128,
                source: BatchSource::Env
            }
        );

        let plan = resolve_batch_plan(&tuning, 384, None, Some(131_072));
        assert_eq!(
            plan,
            BatchPlan {
                size: 300,
                source: BatchSource::Config
            }
        );

        let plan = resolve_batch_plan(&DEFAULTS, 384, None, Some(131_072));
        assert_eq!(plan.source, BatchSource::Adaptive);
    }

    #[test]
    fn invalid_env_falls_back_with_warning() {
        for bad in ["", "abc", "0", "-4", "1.5"] {
            let plan = resolve_batch_plan(&DEFAULTS, 384, Some(bad), Some(131_072));
            assert_eq!(
                plan.source,
                BatchSource::Adaptive,
                "{bad:?} must not resolve to Env"
            );
            assert!(plan.size >= 1);
        }
    }

    #[test]
    fn equation_grows_with_ram_and_shrinks_with_dims() {
        let big_ram = adaptive_batch_size(&DEFAULTS, 384, Some(131_072)); // 128 GB
        let small_ram = adaptive_batch_size(&DEFAULTS, 384, Some(4_096)); // 4 GB
        assert!(big_ram > small_ram, "{big_ram} must exceed {small_ram}");

        let small_dims = adaptive_batch_size(&DEFAULTS, 384, Some(131_072));
        let large_dims = adaptive_batch_size(&DEFAULTS, 1024, Some(131_072));
        assert!(
            large_dims <= small_dims,
            "{large_dims} must not exceed {small_dims}"
        );

        // 128 GB box with 384 dims must beat the old hardcoded 256 cap.
        assert!(
            big_ram > 256,
            "128 GB must yield batch > 256, got {big_ram}"
        );
    }

    #[test]
    fn clamps_at_min_and_hard_max() {
        // 1 MB with 1024 dims: degenerate ratio, scale floors at 1 => base size.
        let tiny = adaptive_batch_size(&DEFAULTS, 1024, Some(1));
        assert_eq!(tiny, 128);

        // Absurd memory with 1024 dims: scale term huge, hard_max caps it.
        let huge = adaptive_batch_size(&DEFAULTS, 1024, Some(u64::MAX / 8));
        assert_eq!(huge, 512);

        let wide = BatchTuning {
            adaptive_batch_min: 400,
            adaptive_batch_factor: 4,
            ..DEFAULTS
        };
        let capped = adaptive_batch_size(&wide, 1024, Some(u64::MAX / 8));
        assert_eq!(capped, 1600, "hard_max must be min * factor when larger");
    }

    #[test]
    fn factor_one_is_flat() {
        let flat = BatchTuning {
            adaptive_batch_min: 64,
            adaptive_batch_factor: 1,
            ..DEFAULTS
        };
        // factor = 1: hard_max is 512, so every result must be <= 64 * 1 * scale
        // clamped; with min = factor the equation stays at or above min but the
        // hard_max ceiling keeps it bounded.
        for mb in [1_024u64, 4_096] {
            assert_eq!(adaptive_batch_size(&flat, 384, Some(mb)), 64);
        }
    }

    #[test]
    fn none_available_mb_uses_min_times_factor() {
        assert_eq!(adaptive_batch_size(&DEFAULTS, 384, None), 128);
        let plan = resolve_batch_plan(&DEFAULTS, 384, None, None);
        assert_eq!(
            plan,
            BatchPlan {
                size: 128,
                source: BatchSource::Adaptive
            }
        );
    }

    #[test]
    fn available_memory_mb_returns_sane_value() {
        let mb = available_memory_mb().expect("sysinfo must report memory here");
        assert!(mb >= 64, "{mb} MB is implausibly low");
    }
}
