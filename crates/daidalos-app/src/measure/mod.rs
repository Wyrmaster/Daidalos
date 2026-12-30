//! The measure tool (AC-8.2). The calculations are plain Rust with tests against analytic values (`geom`, `shape`,
//! `report`, `format`); `extract` turns the viewport selection into those shapes; `tool` is the mode with its card and the overlay line.

pub mod extract;
pub mod format;
pub mod geom;
pub mod report;
pub mod shape;
pub mod sketch;
pub mod tool;
