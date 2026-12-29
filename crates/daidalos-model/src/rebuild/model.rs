//! The result of a rebuild: an immutable snapshot that the UI and the exporters read.

use std::collections::BTreeMap;
use std::sync::Arc;

use daidalos_kernel::{Axis, Kernel, Plane, Shape};
use daidalos_sketch::{EntityId, Profile, ProjectedCurve, Sketch};

use super::meshes::{MeshProblem, MeshSet};
use crate::document::{BodyId, Document, EdgeRef, FaceRef, MAX_ERROR_MESSAGE_CHARS, Operation, StepId, StepState};
use crate::naming::{BodyTopology, NamingError};

/// The bodies at one point of the timeline. Shapes are shared between steps (a step that does not touch a body keeps
/// the same `Arc`), so a cache entry per step costs one pointer per body.
pub type BodySet = BTreeMap<BodyId, Arc<Shape>>;

/// What became of a step in the last rebuild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepStatus {
  /// Built.
  Built,
  /// Switched off by the user and skipped.
  Suppressed,
  /// Failed with this message.
  Failed(String),
  /// Not run because an earlier step failed (or the rebuild was cancelled before it).
  Stale,
  /// After the rollback marker; not run, and not stale either.
  RolledBack,
}

impl StepStatus {
  /// The state to store in the document for this status; `None` for steps beyond the rollback marker, whose state
  /// stays as it was.
  pub fn document_state(&self) -> Option<StepState> {
    match self {
      Self::Built => Some(StepState::Ok),
      Self::Suppressed => Some(StepState::Suppressed),
      Self::Failed(message) => Some(StepState::Error(
        message.chars().take(MAX_ERROR_MESSAGE_CHARS).collect(),
      )),
      Self::Stale => Some(StepState::Stale),
      Self::RolledBack => None,
    }
  }
}

/// The report on one step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepReport {
  /// The step.
  pub id: StepId,
  /// What became of it.
  pub status: StepStatus,
  /// Things the user should know although the step was built (a count that was limited).
  pub warnings: Vec<String>,
}

/// Instrumentation of a rebuild, for tests and the benchmark.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RebuildStats {
  /// The steps that were executed in this rebuild, in order.
  pub executed: Vec<StepId>,
  /// The number of steps taken from the cache.
  pub reused: usize,
}

/// The curves one projected edge of a sketch step became in the plane of the sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct Projection {
  /// The position of the edge in `SketchStep::projected_edges`.
  pub source: usize,
  /// The curves, in plane coordinates (a polyline is several lines).
  pub curves: Vec<ProjectedCurve>,
  /// The entities of these curves in `SketchOutput::sketch`, one per curve.
  pub entities: Vec<EntityId>,
}

/// A solved sketch with its profiles, in the plane it lies on.
#[derive(Debug)]
pub struct SketchOutput {
  /// The plane of the sketch.
  pub plane: Plane,
  /// The solved sketch, with the projected curves added behind the sketch's own entities (see `Sketch::add_projected`):
  /// profiles and the sketch entities of later steps count them.
  pub sketch: Sketch,
  /// Its profiles.
  pub profiles: Vec<Profile>,
  /// The projected edges (the stored data of the sketch has none of them: they follow the bodies).
  pub projections: Vec<Projection>,
}

/// What a step leaves besides bodies.
#[derive(Debug, Default)]
pub enum Datum {
  /// Nothing.
  #[default]
  None,
  /// A construction plane.
  Plane(Plane),
  /// A construction axis.
  Axis(Axis),
  /// A solved sketch.
  Sketch(Arc<SketchOutput>),
}

/// The solid a feature added or removed, kept so a pattern or mirror can repeat the feature.
#[derive(Debug)]
pub struct ToolRecord {
  /// The solid.
  pub shape: Arc<Shape>,
  /// What was done with it.
  pub operation: Operation,
}

/// What one step produced.
#[derive(Debug, Default)]
pub struct StepOutput {
  /// All bodies after the step.
  pub bodies: BodySet,
  /// Plane, axis or sketch.
  pub datum: Datum,
  /// The tool of a feature.
  pub tool: Option<ToolRecord>,
  /// The mesh bodies after the step.
  pub meshes: MeshSet,
  /// Warnings.
  pub warnings: Vec<String>,
}

/// An immutable snapshot of a rebuilt document.
#[derive(Debug)]
pub struct Model {
  pub(super) document: Arc<Document>,
  pub(super) reports: Vec<StepReport>,
  pub(super) bodies: BodySet,
  pub(super) meshes: MeshSet,
  pub(super) sketches: BTreeMap<StepId, Arc<SketchOutput>>,
  pub(super) planes: BTreeMap<StepId, Plane>,
  pub(super) axes: BTreeMap<StepId, Axis>,
  pub(super) mesh_problems: Vec<MeshProblem>,
  pub(super) stats: RebuildStats,
  pub(super) cancelled: bool,
  pub(super) failure: Option<String>,
}

impl Model {
  /// The document that was rebuilt.
  pub fn document(&self) -> &Arc<Document> {
    &self.document
  }

  /// One report per step of the document, in timeline order.
  pub fn reports(&self) -> &[StepReport] {
    &self.reports
  }

  /// The report of a step.
  pub fn report(&self, id: StepId) -> Option<&StepReport> {
    self.reports.iter().find(|report| report.id == id)
  }

  /// The bodies after the last step that was built (the last valid state when a step failed).
  pub fn bodies(&self) -> &BodySet {
    &self.bodies
  }

  /// One body.
  pub fn body(&self, id: BodyId) -> Option<&Arc<Shape>> {
    self.bodies.get(&id)
  }

  /// The last step that was built: the bodies of the model are its result.
  pub fn last_built_step(&self) -> Option<StepId> {
    self
      .reports
      .iter()
      .rev()
      .find(|report| report.status == StepStatus::Built)
      .map(|report| report.id)
  }

  /// The last built step that comes before `step` in the timeline: the step whose result a reference for `step` points
  /// into (a step cannot refer to itself or to later ones). `None` when nothing before it was built.
  pub fn step_before(&self, step: StepId) -> Option<StepId> {
    self
      .reports
      .iter()
      .take_while(|report| report.id != step)
      .filter(|report| report.status == StepStatus::Built)
      .map(|report| report.id)
      .last()
  }

  /// A reference to face `index` (the kernel's index, as the viewport selects it) of a solid body of this model, for a
  /// step that takes a face. Takes the kernel lock. Fails with `UnknownBody` for a body that is not a solid of the
  /// model and with `Missing` for an index that does not exist (a stale selection after a rebuild).
  pub fn face_ref_for(&self, body: BodyId, index: usize) -> Result<FaceRef, NamingError> {
    self.with_topology(body, |topology, step| topology.face_ref(step, Some(body), index))
  }

  /// The solved sketch (plane, geometry, profiles) of a sketch step that was built, for drawing and editing it.
  pub fn sketch_output(&self, step: StepId) -> Option<&Arc<SketchOutput>> {
    self.sketches.get(&step)
  }

  /// Every solved sketch of the model with its step (for picking profiles in the viewport).
  pub fn sketch_outputs(&self) -> impl Iterator<Item = (StepId, &Arc<SketchOutput>)> {
    self.sketches.iter().map(|(step, output)| (*step, output))
  }

  /// The plane a step stands for when it was built: a construction plane, or the plane a sketch lies on.
  pub fn plane_of(&self, step: StepId) -> Option<Plane> {
    self
      .planes
      .get(&step)
      .copied()
      .or_else(|| self.sketches.get(&step).map(|output| output.plane))
  }

  /// The axis of a construction axis step when it was built.
  pub fn axis_of(&self, step: StepId) -> Option<Axis> {
    self.axes.get(&step).copied()
  }

  /// The plane of planar face `index` of a solid body (origin at the centre of the face, normal out of the body), for a
  /// sketch on that face. `None` for a body that is not a solid of the model and for a face that is not planar.
  /// Takes the kernel lock.
  pub fn face_plane(&self, body: BodyId, index: usize) -> Option<Plane> {
    let shape = self.bodies.get(&body)?;
    Kernel::lock().face_plane(shape, index).ok()
  }

  /// The indices of the edges that border face `face` of a solid body (for projecting a face into a sketch). `None` for
  /// a body that is not a solid of the model. Takes the kernel lock.
  pub fn face_edges(&self, body: BodyId, face: usize) -> Option<Vec<usize>> {
    let shape = self.bodies.get(&body)?;
    let map = Kernel::lock().edge_face_map(shape).ok()?;
    Some(
      map
        .iter()
        .enumerate()
        .filter(|(_, faces)| faces.contains(&face))
        .map(|(edge, _)| edge)
        .collect(),
    )
  }

  /// A reference to edge `index` of a solid body; see [`Model::face_ref_for`].
  pub fn edge_ref_for(&self, body: BodyId, index: usize) -> Result<EdgeRef, NamingError> {
    self.with_topology(body, |topology, step| topology.edge_ref(step, Some(body), index))
  }

  fn with_topology<T>(
    &self,
    body: BodyId,
    action: impl FnOnce(&BodyTopology, StepId) -> Result<T, NamingError>,
  ) -> Result<T, NamingError> {
    let shape = self.bodies.get(&body).ok_or(NamingError::UnknownBody(body))?;
    let step = self.last_built_step().ok_or(NamingError::UnknownBody(body))?;
    let kernel = Kernel::lock();
    action(&BodyTopology::new(&kernel, shape), step)
  }

  /// The mesh bodies (imported STL and 3MF) after the last step that was built, in mm. They are reference bodies:
  /// move and scale steps place them, no other step works on them.
  pub fn meshes(&self) -> &MeshSet {
    &self.meshes
  }

  /// The mesh bodies that could not be loaded (missing asset source, unreadable or changed file).
  pub fn mesh_problems(&self) -> &[MeshProblem] {
    &self.mesh_problems
  }

  /// What the rebuild did.
  pub fn stats(&self) -> &RebuildStats {
    &self.stats
  }

  /// Whether the rebuild was cancelled; the model then holds what was built until then.
  pub fn is_cancelled(&self) -> bool {
    self.cancelled
  }

  /// A failure of the rebuild as a whole (an internal error), if any.
  pub fn failure(&self) -> Option<&str> {
    self.failure.as_deref()
  }

  /// Whether every step is built or suppressed and nothing went wrong.
  pub fn is_complete(&self) -> bool {
    !self.cancelled
      && self.failure.is_none()
      && self
        .reports
        .iter()
        .all(|report| matches!(report.status, StepStatus::Built | StepStatus::Suppressed))
  }

  /// The states to store in the document: step id and state, for every step the rebuild decided about. After a
  /// cancelled rebuild the steps it did not reach are left out (they are not stale, just not checked).
  pub fn document_states(&self) -> Vec<(StepId, StepState)> {
    self
      .reports
      .iter()
      .filter(|report| !(self.cancelled && report.status == StepStatus::Stale))
      .filter_map(|report| report.status.document_state().map(|state| (report.id, state)))
      .collect()
  }
}
