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
