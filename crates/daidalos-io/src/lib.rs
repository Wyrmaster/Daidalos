//! Project file, mesh export and import, STEP via the kernel.
//!
//! The project file (`.daidalos`) is in [`project`]; see the crate README for the container layout and the limits.

pub mod project;

#[cfg(test)]
mod tests;

pub use project::{
  Assets, Limits, Migrations, PROJECT_EXTENSION, Project, ProjectError, ProjectReader, model_step_bytes,
  model_step_bytes_locked, read_project, read_project_bytes, write_project, write_project_bytes,
};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");
