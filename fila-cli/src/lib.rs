//! `fila` — one CLI over two engines.
//!
//! The `demongrep` module wraps dgrep's index/search pipeline and returns in-memory
//! products; the `brahm` module wraps brahm's analysis pipeline the same way. Rendering
//! and disk writes live in `render` and `brahm::reporting` respectively and are always a
//! separate, explicit step after the data calls.
//!
//! Public errors are [`anyhow::Error`]; both backends (thiserror 1.x / 2.x) convert into
//! that single error path.

pub mod brahm;
pub mod config;
pub mod demongrep;
pub mod model;
pub mod render;
pub mod resolution;
pub mod unify;
