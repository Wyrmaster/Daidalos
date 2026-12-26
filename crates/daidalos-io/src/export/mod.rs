//! The export pipeline (T-24): from a model snapshot to STL, 3MF and STEP files.
//!
//! Two phases, so the dialog can warn before it writes (AC-7.3): [`prepare_export`] chooses the bodies, tessellates
//! the solids with the quality (AC-7.2), checks every mesh and returns a [`PreparedExport`] with its
//! [`ExportReport`]; [`PreparedExport::write_file`] writes it atomically. [`export_to_file`] does both. See the crate
//! README for the rules (units, skipped bodies, watertight check).

mod error;
mod hooks;
mod options;
mod prepare;
mod report;
mod write;

pub use error::ExportError;
pub use hooks::{ExportHooks, ExportProgress, ExportStage};
pub use options::{
  CUSTOM_ANGLE_RANGE, CUSTOM_DEVIATION_RANGE, ExportFormat, ExportOptions, ExportPreset, ExportQuality,
};
pub use prepare::prepare_export;
pub use report::{ExportReport, MeshCheck, PartReport, SkipReason, SkippedBody};
pub use write::PreparedExport;

use std::path::Path;

use daidalos_model::mesh::ExportGroup;
use daidalos_model::rebuild::Model;

/// Prepares and writes an export in one go; returns the report (including what was skipped).
pub fn export_to_file(
  model: &Model,
  group: &ExportGroup,
  options: &ExportOptions,
  path: &Path,
  hooks: &mut ExportHooks<'_>,
) -> Result<ExportReport, ExportError> {
  let prepared = prepare_export(model, group, options, hooks)?;
  prepared.write_file(path, hooks)?;
  Ok(prepared.into_report())
}

/// Prepares an export and returns the file in memory with the report.
pub fn export_to_bytes(
  model: &Model,
  group: &ExportGroup,
  options: &ExportOptions,
  hooks: &mut ExportHooks<'_>,
) -> Result<(Vec<u8>, ExportReport), ExportError> {
  let prepared = prepare_export(model, group, options, hooks)?;
  let bytes = prepared.to_bytes(hooks)?;
  Ok((bytes, prepared.into_report()))
}
