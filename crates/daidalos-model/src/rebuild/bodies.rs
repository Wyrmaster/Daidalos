//! Reading bodies out of a [`Model`]: solids and mesh bodies side by side (T-18).

use std::sync::Arc;

use daidalos_kernel::{BoundingBox, Kernel, KernelError, Mesh, MeshQuality};
use thiserror::Error;

use super::model::Model;
use crate::document::BodyId;
use crate::mesh::{ExportGroup, ExportList, ExportPart, ExportSource, MeshData, MeshError, MeshMeasure, MeshTopology};

/// Why a body could not be read.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum BodyError {
  /// The document has no such body.
  #[error("body {0} does not exist")]
  Unknown(BodyId),
  /// The body exists but the rebuild did not make it (a step failed, was cancelled or is rolled back).
  #[error("'{0}' was not built by the last rebuild")]
  NotBuilt(String),
  /// The kernel failed.
  #[error("{0}")]
  Kernel(#[from] KernelError),
  /// The mesh was refused.
  #[error("{0}")]
  Mesh(#[from] MeshError),
}

/// What the viewport draws for a body.
#[derive(Debug, Clone)]
pub enum BodyView {
  /// The tessellation of a solid, with face ranges for picking and edge polylines.
  Solid(Mesh),
  /// An imported mesh as it is; [`MeshData::vertex_normals`] gives smooth normals when wanted.
  Mesh(Arc<MeshData>),
}

/// The numbers of the properties panel for a body (AC-8.3), solid or mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyMeasure {
  /// Bounding box in mm.
  pub bounds: BoundingBox,
  /// Surface area in mm^2.
  pub area: f64,
  /// Volume in mm^3; `None` for a mesh that is not closed and consistently wound.
  pub volume: Option<f64>,
  /// The edge check, for a mesh body (`None` for a solid).
  pub mesh: Option<MeshTopology>,
}

/// The distance between two bodies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyDistance {
  /// Distance in mm.
  pub distance: f64,
  /// `true` between two solids (exact, from the kernel). When a mesh body is involved it is the distance of the
  /// bounding boxes: a lower bound, 0 when the boxes overlap.
  pub exact: bool,
}

impl BodyMeasure {
  fn of_mesh(measure: MeshMeasure) -> Self {
    Self {
      bounds: measure.bounds,
      area: measure.area,
      volume: measure.volume(),
      mesh: Some(measure.topology),
    }
  }
}

impl Model {
  fn body_label(&self, id: BodyId) -> Result<String, BodyError> {
    self
      .document()
      .body(id)
      .map(|body| body.name.clone())
      .ok_or(BodyError::Unknown(id))
  }

  /// The mesh body, if `id` is one that was loaded.
  pub fn mesh(&self, id: BodyId) -> Option<&Arc<MeshData>> {
    self.meshes.get(&id)
  }

  /// What to draw for a body: the kernel tessellation of a solid with the given preset, or the mesh itself.
  pub fn view(&self, kernel: &Kernel, id: BodyId, quality: MeshQuality) -> Result<BodyView, BodyError> {
    if let Some(mesh) = self.mesh(id) {
      return Ok(BodyView::Mesh(Arc::clone(mesh)));
    }
    let shape = self.body(id).ok_or_else(|| self.missing(id))?;
    Ok(BodyView::Solid(kernel.mesh(shape, quality)?))
  }

  /// Bounding box, area and volume of a body.
  pub fn measure(&self, kernel: &Kernel, id: BodyId) -> Result<BodyMeasure, BodyError> {
    if let Some(mesh) = self.mesh(id) {
      return Ok(BodyMeasure::of_mesh(mesh.measure()));
    }
    let shape = self.body(id).ok_or_else(|| self.missing(id))?;
    Ok(BodyMeasure {
      bounds: kernel.bounding_box(shape)?,
      area: kernel.area(shape)?,
      volume: Some(kernel.volume(shape)?),
      mesh: None,
    })
  }

  /// The bounding box of a body in mm.
  pub fn bounds(&self, kernel: &Kernel, id: BodyId) -> Result<BoundingBox, BodyError> {
    match self.mesh(id) {
      Some(mesh) => Ok(mesh.bounds()),
      None => Ok(kernel.bounding_box(self.body(id).ok_or_else(|| self.missing(id))?)?),
    }
  }

  /// The distance between two bodies: exact between solids, the distance of the bounding boxes when a mesh body is
  /// involved (see [`BodyDistance::exact`]).
  pub fn distance(&self, kernel: &Kernel, first: BodyId, second: BodyId) -> Result<BodyDistance, BodyError> {
    let solids = (self.body(first), self.body(second));
    if let (Some(a), Some(b)) = solids {
      return Ok(BodyDistance {
        distance: kernel.distance(a, b)?.distance,
        exact: true,
      });
    }
    let (a, b) = (self.bounds(kernel, first)?, self.bounds(kernel, second)?);
    Ok(BodyDistance {
      distance: box_gap(&a, &b),
      exact: false,
    })
  }

  /// The meshes of an export group: solids tessellated with `quality`, mesh bodies as they are, nothing joined.
  pub fn export_list(
    &self,
    kernel: &Kernel,
    group: &ExportGroup,
    quality: MeshQuality,
  ) -> Result<ExportList, BodyError> {
    let mut list = ExportList::default();
    for &id in &group.bodies {
      let name = self.body_label(id)?;
      let (source, mesh) = match self.view(kernel, id, quality)? {
        BodyView::Mesh(mesh) => (ExportSource::Mesh, mesh),
        BodyView::Solid(mesh) => (ExportSource::Solid, Arc::new(MeshData::from_kernel_mesh(&mesh)?)),
      };
      list.parts.push(ExportPart {
        body: id,
        name,
        source,
        mesh,
      });
    }
    Ok(list)
  }

  fn missing(&self, id: BodyId) -> BodyError {
    match self.body_label(id) {
      Ok(name) => BodyError::NotBuilt(name),
      Err(error) => error,
    }
  }
}

/// The distance between two boxes: 0 when they overlap or touch.
fn box_gap(a: &BoundingBox, b: &BoundingBox) -> f64 {
  (0..3)
    .map(|axis| (a.min[axis] - b.max[axis]).max(b.min[axis] - a.max[axis]).max(0.0))
    .map(|gap| gap * gap)
    .sum::<f64>()
    .sqrt()
}
