//! Phase two of an export: writing the prepared bodies to a file or to memory.

use std::borrow::Cow;
use std::fs::File;
use std::io::{BufWriter, Cursor, Seek, Write};
use std::path::Path;
use std::sync::Arc;

use daidalos_kernel::{Kernel, Shape};
use daidalos_model::mesh::{ExportPart, MeshData};

use super::error::ExportError;
use super::hooks::{ExportHooks, ExportStage};
use super::options::{ExportFormat, ExportOptions};
use super::report::ExportReport;
use crate::project::ProjectError;
use crate::project::atomic::write_atomically;
use crate::stl::{StlLimits, write_stl_ascii_parts, write_stl_binary_parts};
use crate::threemf::{ThreeMfLimits, ThreeMfPart, write_3mf_in_unit};

/// An export that is ready to be written: the triangles (or solids) are made and checked, the report is known.
pub struct PreparedExport {
  options: ExportOptions,
  parts: Vec<ExportPart>,
  shapes: Vec<Arc<Shape>>,
  report: ExportReport,
}

impl PreparedExport {
  pub(super) fn meshes(options: ExportOptions, parts: Vec<ExportPart>, report: ExportReport) -> Self {
    Self {
      options,
      parts,
      shapes: Vec::new(),
      report,
    }
  }

  pub(super) fn solids(options: ExportOptions, shapes: Vec<Arc<Shape>>, report: ExportReport) -> Self {
    Self {
      options,
      parts: Vec::new(),
      shapes,
      report,
    }
  }

  /// What the export contains: sizes, edge check, skipped bodies.
  pub fn report(&self) -> &ExportReport {
    &self.report
  }

  /// The report, giving up the prepared data.
  pub fn into_report(self) -> ExportReport {
    self.report
  }

  /// The meshes in mm, one per body (empty for STEP).
  pub fn parts(&self) -> &[ExportPart] {
    &self.parts
  }

  /// The meshes in the unit of the file: borrowed when it is mm, scaled copies otherwise.
  fn scaled(&self) -> Result<Vec<Cow<'_, MeshData>>, ExportError> {
    let factor = 1.0 / self.options.unit_in_mm();
    self
      .parts
      .iter()
      .map(|part| {
        if self.options.unit_in_mm() == 1.0 {
          Ok(Cow::Borrowed(&*part.mesh))
        } else {
          Ok(Cow::Owned(part.mesh.scaled(factor)?))
        }
      })
      .collect()
  }

  /// The STEP file of the chosen solids. The kernel lock is held while OpenCascade writes (through a temporary file of
  /// its own); the file the user chose is written after the lock is released.
  fn step_bytes(&self) -> Result<Vec<u8>, ExportError> {
    let shapes: Vec<&Shape> = self.shapes.iter().map(|shape| &**shape).collect();
    Kernel::lock()
      .write_step_bytes(&shapes)
      .map_err(|error| ExportError::Step(error.to_string()))
  }

  /// Writes the file to `out`. STL: all bodies one after the other as one mesh (nothing joined); 3MF: one object per
  /// body; STEP: the solids as the kernel writes them.
  fn write_to<W: Write + Seek>(&self, out: &mut W) -> Result<(), ExportError> {
    match self.options.format {
      ExportFormat::Step => out
        .write_all(&self.step_bytes()?)
        .map_err(|error| ExportError::File(ProjectError::io("cannot write the file", error))),
      _ => self.write_meshes(out),
    }
  }

  fn write_meshes<W: Write + Seek>(&self, out: &mut W) -> Result<(), ExportError> {
    let scaled = self.scaled()?;
    let meshes: Vec<&MeshData> = scaled.iter().map(|mesh| &**mesh).collect();
    match self.options.format {
      ExportFormat::StlAscii => write_stl_ascii_parts(&meshes, out, &StlLimits::default())?,
      ExportFormat::ThreeMf => self.write_objects(&meshes, out)?,
      _ => write_stl_binary_parts(&meshes, out, &StlLimits::default())?,
    }
    Ok(())
  }

  /// One 3MF object per body, named after the body.
  fn write_objects<W: Write + Seek>(&self, meshes: &[&MeshData], out: &mut W) -> Result<(), ExportError> {
    let parts: Vec<ThreeMfPart<'_>> = self
      .parts
      .iter()
      .zip(meshes)
      .map(|(part, mesh)| ThreeMfPart { name: &part.name, mesh })
      .collect();
    write_3mf_in_unit(&parts, out, &ThreeMfLimits::default(), self.options.three_mf_unit())?;
    Ok(())
  }

  /// The whole file in memory.
  pub fn to_bytes(&self, hooks: &mut ExportHooks<'_>) -> Result<Vec<u8>, ExportError> {
    hooks.check()?;
    hooks.report(ExportStage::Write, 0, 1, "");
    let mut out = Cursor::new(Vec::new());
    self.write_to(&mut out)?;
    Ok(out.into_inner())
  }

  /// Writes the file atomically (a temporary file next to the target, then rename: the target is either the old file
  /// or the complete new one). A cancel before the rename removes the temporary file and leaves the target alone.
  pub fn write_file(&self, path: &Path, hooks: &mut ExportHooks<'_>) -> Result<(), ExportError> {
    hooks.check()?;
    hooks.report(ExportStage::Write, 0, 1, "");
    let mut failure: Option<ExportError> = None;
    let outcome = write_atomically(path, |file: &mut File| {
      let mut buffered = BufWriter::new(file);
      let result = self.write_to(&mut buffered).and_then(|()| {
        buffered
          .flush()
          .map_err(|error| ExportError::File(ProjectError::io("cannot write the file", error)))
      });
      let result = result.and_then(|()| hooks.check());
      result.map_err(|error| {
        let message = error.to_string();
        failure = Some(error);
        ProjectError::Invalid(message)
      })
    });
    match outcome {
      Ok(()) => Ok(()),
      Err(error) => Err(failure.unwrap_or(ExportError::File(error))),
    }
  }
}
