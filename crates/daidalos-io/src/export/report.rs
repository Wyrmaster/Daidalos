//! What an export found and did: the report the dialog shows before and after writing.

use daidalos_kernel::BoundingBox;
use daidalos_model::document::BodyId;
use daidalos_model::mesh::{ExportSource, MeshData};

use super::options::{ExportFormat, ExportQuality};
use daidalos_model::expr::Unit;

/// The result of pairing the edges of one exported mesh (AC-7.3). Vertices at exactly the same position (the same
/// `f32` bits) count as one, so the separate faces of a tessellation join up; tests show the kernel's faces share
/// their edge points bit for bit, so no tolerance is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshCheck {
  /// Edges that belong to one triangle only (holes in the surface).
  pub open_edges: usize,
  /// Edges shared by more than two triangles.
  pub non_manifold_edges: usize,
  /// Edges of two triangles that run the same way (a flipped neighbour: normals do not agree).
  pub inconsistent_edges: usize,
  /// Triangles that repeat a vertex or have no area.
  pub degenerate_triangles: usize,
}

impl MeshCheck {
  /// Checks a mesh in mm.
  pub fn of(mesh: &MeshData) -> Self {
    let topology = mesh.topology();
    Self {
      open_edges: topology.open_edges,
      non_manifold_edges: topology.non_manifold_edges,
      inconsistent_edges: topology.inconsistent_edges,
      degenerate_triangles: mesh.degenerate_triangles(),
    }
  }

  /// Every edge belongs to exactly two triangles.
  pub fn is_watertight(&self) -> bool {
    self.open_edges == 0 && self.non_manifold_edges == 0
  }

  /// Watertight and all triangles agree on the direction (outward normals everywhere).
  pub fn is_oriented(&self) -> bool {
    self.is_watertight() && self.inconsistent_edges == 0
  }

  /// The sentences for a mesh called `name`: an open or inconsistent mesh, triangles without area.
  pub fn warnings(&self, name: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Some(problem) = self.problem() {
      warnings.push(format!("'{name}' is not a closed mesh: {problem}"));
    }
    if self.degenerate_triangles > 0 {
      warnings.push(format!(
        "'{name}' has {} triangles without area",
        self.degenerate_triangles
      ));
    }
    warnings
  }

  /// A text for the warning of the dialog, or `None` when the mesh is closed and consistently wound.
  pub fn problem(&self) -> Option<String> {
    let mut found = Vec::new();
    let counts = [
      (self.open_edges, "open edges (holes)"),
      (self.non_manifold_edges, "non-manifold edges"),
      (self.inconsistent_edges, "edges with inconsistent orientation"),
    ];
    for (count, what) in counts {
      if count > 0 {
        found.push(format!("{count} {what}"));
      }
    }
    (!found.is_empty()).then(|| found.join(", "))
  }
}

/// Why a body was left out of an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
  /// The document has no such body.
  Unknown,
  /// The last rebuild did not make it (a step failed or is rolled back, or the mesh file could not be read).
  NotBuilt,
  /// A mesh body cannot be written to STEP.
  MeshInStep,
}

impl SkipReason {
  /// A sentence for the dialog.
  pub fn message(self) -> &'static str {
    match self {
      Self::Unknown => "the body does not exist",
      Self::NotBuilt => "it was not built by the last rebuild (a step failed or is rolled back)",
      Self::MeshInStep => "an imported mesh cannot be written to STEP",
    }
  }
}

/// A body that was not exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedBody {
  /// The body.
  pub body: BodyId,
  /// Its name (`Body 7` when it does not exist).
  pub name: String,
  /// Why.
  pub reason: SkipReason,
}

/// One exported body.
#[derive(Debug, Clone, PartialEq)]
pub struct PartReport {
  /// The body.
  pub body: BodyId,
  /// Its name (the object name in 3MF).
  pub name: String,
  /// Solid (tessellated, or exact in STEP) or imported mesh.
  pub source: ExportSource,
  /// Triangles written (0 for STEP).
  pub triangles: usize,
  /// The bounding box in mm.
  pub bounds: BoundingBox,
  /// The edge check of the mesh; `None` for STEP.
  pub check: Option<MeshCheck>,
}

/// What an export contains and what is wrong with it. Built before anything is written, so the dialog can warn and
/// still let the user export.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportReport {
  /// The format.
  pub format: ExportFormat,
  /// The mesh quality used (ignored for STEP).
  pub quality: ExportQuality,
  /// The unit of the numbers in the file (always mm for STEP).
  pub unit: Unit,
  /// The exported bodies in file order.
  pub parts: Vec<PartReport>,
  /// The bodies that were left out, with the reason.
  pub skipped: Vec<SkippedBody>,
  /// The bounding box of all parts together in mm.
  pub bounds: BoundingBox,
}

impl ExportReport {
  /// The size of everything along x, y, z in mm: what the slicer shows when the unit is mm (AC-7.5).
  pub fn size_mm(&self) -> [f64; 3] {
    self.bounds.size()
  }

  /// The size in the unit of the file: the numbers the slicer reads, in `unit`.
  pub fn size_in_unit(&self) -> [f64; 3] {
    self.size_mm().map(|value| value / self.unit.factor())
  }

  /// The total number of triangles.
  pub fn triangles(&self) -> usize {
    self.parts.iter().map(|part| part.triangles).sum()
  }

  /// The parts whose mesh is not closed or not consistently wound (AC-7.3): the dialog warns about them and still
  /// lets the user export.
  pub fn problem_parts(&self) -> Vec<&PartReport> {
    self
      .parts
      .iter()
      .filter(|part| part.check.is_some_and(|check| !check.is_oriented()))
      .collect()
  }

  /// Every part is closed and consistently wound (always true for STEP, which has no mesh).
  pub fn is_watertight(&self) -> bool {
    self.problem_parts().is_empty()
  }

  /// Sentences for the dialog: open meshes, skipped bodies, degenerate triangles.
  pub fn warnings(&self) -> Vec<String> {
    let mut warnings = Vec::new();
    for part in &self.parts {
      if let Some(check) = part.check {
        warnings.extend(check.warnings(&part.name));
      }
    }
    for skipped in &self.skipped {
      warnings.push(format!(
        "'{}' was not exported: {}",
        skipped.name,
        skipped.reason.message()
      ));
    }
    warnings
  }
}

/// The box around two boxes.
pub(super) fn union(a: &BoundingBox, b: &BoundingBox) -> BoundingBox {
  BoundingBox {
    min: [0, 1, 2].map(|axis| a.min[axis].min(b.min[axis])),
    max: [0, 1, 2].map(|axis| a.max[axis].max(b.max[axis])),
  }
}
