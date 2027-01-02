// SPDX-License-Identifier: blessing
//! `fila` — one CLI over two engines.
//!
//! The `dgrep` module wraps dgrep's index/search pipeline and returns in-memory
//! products; the `grahm` module wraps grahm's analysis pipeline the same way. Rendering
//! and disk writes live in `render` and `grahm::reporting` respectively and are always a
//! separate, explicit step after the data calls.
//!
//! Public errors are [`anyhow::Error`]; both backends (thiserror 1.x / 2.x) convert into
//! that single error path.

pub mod budget;
pub mod candidates;
pub mod cli;
pub mod config;
pub mod dgrep;
pub mod grahm;
pub mod grahm_filter;
pub mod model;
pub mod render;
pub mod resolution;
pub mod unify;
