//! Document, timeline, parameters, expressions, rebuild and undo.
//!
//! - [`expr`]: the expression language (units, dimensions, functions).
//! - [`parameters`]: user parameters, their dependency graph and evaluation.
//! - [`document`]: the document (timeline of steps, bodies), its rules and its JSON form.
//! - [`naming`]: stable references to faces and edges (T-15).
//! - [`history`]: undo and redo through document snapshots (T-17).
//! - [`mesh`]: mesh bodies, their measuring, transforms and export grouping (T-18).
//! - [`rebuild`]: the rebuild engine with per-step cache, worker thread, progress and cancel (T-14).

pub mod document;
pub mod expr;
pub mod history;
pub mod mesh;
pub mod naming;
pub mod parameters;
pub mod rebuild;

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests;
