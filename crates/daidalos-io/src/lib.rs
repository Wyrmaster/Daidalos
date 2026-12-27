//! Project file, mesh export and import, STEP via the kernel.
//!
//! The project file (`.daidalos`) is in [`project`]; see the crate README for the container layout and the limits.
//! Triangle mesh files are in [`stl`] (binary and ASCII STL) and [`threemf`] (3MF).

pub mod export;
pub mod import;
pub mod project;
pub mod recovery;
pub mod stl;
pub mod threemf;

#[cfg(test)]
mod tests;

pub use export::{
  ExportError, ExportFormat, ExportHooks, ExportOptions, ExportPreset, ExportQuality, ExportReport, PreparedExport,
  export_to_bytes, export_to_file, prepare_export,
};
pub use import::{
  AssetStore, ImportError, ImportFormat, ImportOptions, ImportPreview, ImportReport, analyze_import,
  analyze_import_file,
};
pub use project::{
  Assets, Limits, Migrations, PROJECT_EXTENSION, Project, ProjectError, ProjectReader, model_step_bytes,
  model_step_bytes_locked, read_project, read_project_bytes, write_project, write_project_bytes,
};
pub use recovery::{
  AutosaveConfig, Autosaver, RecoverableFile, RecoveryError, TickOutcome, default_recovery_dir, delete_recovery,
  find_recoverable, recover, recovery_dir_in,
};
pub use stl::{
  StlError, StlFormat, StlLimits, detect_format, read_stl, read_stl_with, stl_binary_bytes, write_stl_ascii,
  write_stl_binary,
};
pub use threemf::{
  ImportedMeshes, ImportedPart, ThreeMfError, ThreeMfLimits, ThreeMfOptions, ThreeMfPart, ThreeMfUnit, read_3mf,
  write_3mf, write_3mf_bytes, write_3mf_with,
};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");
