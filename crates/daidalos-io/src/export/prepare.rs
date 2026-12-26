//! Phase one of an export: choose the bodies, make triangles, check them. Nothing is written yet, so the dialog can
//! show the report (warnings, size) and the user can still go on.

use std::sync::Arc;

use daidalos_kernel::{BoundingBox, Kernel, Shape};
use daidalos_model::document::BodyId;
use daidalos_model::mesh::{ExportGroup, ExportPart, ExportSource, MeshData};
use daidalos_model::rebuild::Model;

use super::error::ExportError;
use super::hooks::{ExportHooks, ExportStage};
use super::options::{ExportFormat, ExportOptions, ExportQuality};
use super::report::{ExportReport, MeshCheck, PartReport, SkipReason, SkippedBody, union};
use super::write::PreparedExport;

/// What a chosen body is, in the model snapshot.
enum Source {
  Solid(Arc<Shape>),
  Mesh(Arc<MeshData>),
}

struct Item {
  id: BodyId,
  name: String,
  source: Source,
}

/// Looks at every chosen body once (a body named twice counts once). Bodies the snapshot cannot give are skipped with
/// the reason instead of failing the export: a failed step in an unrelated part of the timeline must not block the
/// export of the bodies that did build.
fn classify(model: &Model, group: &ExportGroup, format: ExportFormat) -> (Vec<Item>, Vec<SkippedBody>) {
  let mut items: Vec<Item> = Vec::new();
  let mut skipped = Vec::new();
  for &id in &group.bodies {
    if items.iter().any(|item| item.id == id) || skipped.iter().any(|skip: &SkippedBody| skip.body == id) {
      continue;
    }
    let name = model
      .document()
      .body(id)
      .map_or_else(|| format!("body {id}"), |body| body.name.clone());
    match source_of(model, id, format) {
      Ok(source) => items.push(Item { id, name, source }),
      Err(reason) => skipped.push(SkippedBody { body: id, name, reason }),
    }
  }
  (items, skipped)
}

fn source_of(model: &Model, id: BodyId, format: ExportFormat) -> Result<Source, SkipReason> {
  if let Some(mesh) = model.mesh(id) {
    return if format.is_mesh() {
      Ok(Source::Mesh(Arc::clone(mesh)))
    } else {
      Err(SkipReason::MeshInStep)
    };
  }
  if let Some(shape) = model.body(id) {
    return Ok(Source::Solid(Arc::clone(shape)));
  }
  if model.document().body(id).is_some() {
    Err(SkipReason::NotBuilt)
  } else {
    Err(SkipReason::Unknown)
  }
}

fn nothing_to_export(skipped: &[SkippedBody]) -> ExportError {
  let reasons: Vec<String> = skipped
    .iter()
    .map(|skip| format!("'{}': {}", skip.name, skip.reason.message()))
    .collect();
  if reasons.is_empty() {
    ExportError::NothingToExport("no body was chosen".into())
  } else {
    ExportError::NothingToExport(reasons.join("; "))
  }
}

/// Tessellates one solid. The kernel lock is held for this one call only.
fn tessellate(shape: &Shape, quality: ExportQuality, name: &str) -> Result<Arc<MeshData>, ExportError> {
  let failed = |message: String| ExportError::Tessellation {
    name: name.to_string(),
    message,
  };
  let mesh = {
    let kernel = Kernel::lock();
    kernel.mesh_with(shape, quality.deviation(), quality.angle())
  }
  .map_err(|error| failed(error.to_string()))?;
  MeshData::from_kernel_mesh(&mesh)
    .map(Arc::new)
    .map_err(|error| failed(error.to_string()))
}

fn mesh_parts(
  items: Vec<Item>,
  quality: ExportQuality,
  hooks: &mut ExportHooks<'_>,
) -> Result<Vec<ExportPart>, ExportError> {
  let total = items.len();
  let mut parts = Vec::with_capacity(total);
  for (at, item) in items.into_iter().enumerate() {
    hooks.check()?;
    hooks.report(ExportStage::Tessellate, at, total, &item.name);
    let (source, mesh) = match item.source {
      Source::Mesh(mesh) => (ExportSource::Mesh, mesh),
      Source::Solid(shape) => (ExportSource::Solid, tessellate(&shape, quality, &item.name)?),
    };
    parts.push(ExportPart {
      body: item.id,
      name: item.name,
      source,
      mesh,
    });
  }
  hooks.check()?;
  Ok(parts)
}

fn part_report(part: &ExportPart) -> PartReport {
  PartReport {
    body: part.body,
    name: part.name.clone(),
    source: part.source,
    triangles: part.mesh.triangle_count(),
    bounds: part.mesh.bounds(),
    check: Some(MeshCheck::of(&part.mesh)),
  }
}

fn step_reports(items: &[Item]) -> Result<Vec<PartReport>, ExportError> {
  let kernel = Kernel::lock();
  items
    .iter()
    .map(|item| {
      let Source::Solid(shape) = &item.source else {
        return Err(ExportError::Step("an imported mesh cannot be written to STEP".into()));
      };
      let bounds = kernel
        .bounding_box(shape)
        .map_err(|error| ExportError::Step(error.to_string()))?;
      Ok(PartReport {
        body: item.id,
        name: item.name.clone(),
        source: ExportSource::Solid,
        triangles: 0,
        bounds,
        check: None,
      })
    })
    .collect()
}

fn total_bounds(parts: &[PartReport]) -> BoundingBox {
  parts
    .iter()
    .map(|part| part.bounds)
    .reduce(|a, b| union(&a, &b))
    .unwrap_or(BoundingBox {
      min: [0.0; 3],
      max: [0.0; 3],
    })
}

fn report_of(options: &ExportOptions, parts: Vec<PartReport>, skipped: Vec<SkippedBody>) -> ExportReport {
  ExportReport {
    format: options.format,
    quality: options.quality,
    unit: if options.format.is_mesh() {
      options.unit
    } else {
      daidalos_model::expr::Unit::Mm
    },
    bounds: total_bounds(&parts),
    parts,
    skipped,
  }
}

/// Chooses the bodies of `group` from the model snapshot, tessellates the solids (mesh formats) and checks every mesh.
/// Mesh bodies are taken as they are. Bodies that were not built, do not exist, or cannot go into the format (a mesh
/// into STEP) are skipped and listed in the report; with nothing left it is an error. The kernel lock is taken for one
/// body at a time and never while the progress callback runs. Nothing is written: call
/// [`PreparedExport::write_file`] or [`PreparedExport::to_bytes`] next.
pub fn prepare_export(
  model: &Model,
  group: &ExportGroup,
  options: &ExportOptions,
  hooks: &mut ExportHooks<'_>,
) -> Result<PreparedExport, ExportError> {
  options.check()?;
  hooks.check()?;
  let (items, skipped) = classify(model, group, options.format);
  if items.is_empty() {
    return Err(nothing_to_export(&skipped));
  }
  if options.format.is_mesh() {
    let parts = mesh_parts(items, options.quality, hooks)?;
    let reports = parts.iter().map(part_report).collect();
    let report = report_of(options, reports, skipped);
    return Ok(PreparedExport::meshes(*options, parts, report));
  }
  let reports = step_reports(&items)?;
  let shapes = items
    .into_iter()
    .filter_map(|item| match item.source {
      Source::Solid(shape) => Some(shape),
      Source::Mesh(_) => None,
    })
    .collect();
  Ok(PreparedExport::solids(
    *options,
    shapes,
    report_of(options, reports, skipped),
  ))
}
