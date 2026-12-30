//! What a step refers to, used to validate a document and (later) to check reordering and deletion.

use super::feature::{
  AxisDefinition, CombineStep, ConstructionAxisStep, ConstructionPlaneStep, DraftStep, EdgeDressUp, Extent,
  ExtentTarget, ExtrudeStep, HoleStep, ImportedStep, LoftStep, MirrorStep, MoveStep, Operation, PatternKind,
  PatternStep, PlaneDefinition, RevolveStep, ScaleCentre, ScaleStep, ShellStep, SketchStep, SweepStep,
};
use super::ids::{BodyId, StepId};
use super::reference::{AxisRef, EdgeRef, FaceRef, PathRef, PlaneRef, ProfileRef};

/// What kind of step a reference must point to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepNeed {
  /// A sketch step.
  Sketch,
  /// A construction plane step.
  Plane,
  /// A construction axis step.
  Axis,
  /// A step that builds a feature: not a sketch and not construction geometry.
  Feature,
  /// Any step (faces and edges belong to the result of any step).
  Any,
}

/// The references of one step.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct References {
  /// Steps that must come earlier, with the kind they must have.
  pub steps: Vec<(StepId, StepNeed)>,
  /// Bodies that must exist.
  pub bodies: Vec<BodyId>,
  /// Bodies the step creates itself (an imported solid): they must exist and name this step as their creator.
  pub produces: Vec<BodyId>,
  /// Other list entries of the step (hole centres, dimension bindings) that only count towards the size limit.
  pub extra: usize,
}

impl References {
  /// The number of references.
  pub fn count(&self) -> usize {
    self.steps.len() + self.bodies.len() + self.extra
  }
}

/// Gathers references from the payload of a step.
#[derive(Debug, Default)]
pub struct Collector {
  found: References,
}

impl Collector {
  pub(crate) fn finish(self) -> References {
    self.found
  }

  fn items(&mut self, count: usize) {
    self.found.extra += count;
  }

  fn step(&mut self, id: StepId, need: StepNeed) {
    self.found.steps.push((id, need));
  }

  fn body(&mut self, id: BodyId) {
    self.found.bodies.push(id);
  }

  fn bodies(&mut self, ids: &[BodyId]) {
    ids.iter().for_each(|&id| self.body(id));
  }

  fn profile(&mut self, profile: &ProfileRef) {
    self.step(profile.sketch, StepNeed::Sketch);
  }

  fn face(&mut self, face: &FaceRef) {
    self.step(face.step, StepNeed::Any);
  }

  fn edge(&mut self, edge: &EdgeRef) {
    self.step(edge.step, StepNeed::Any);
  }

  fn plane(&mut self, plane: &PlaneRef) {
    match plane {
      PlaneRef::Origin { .. } => {}
      PlaneRef::Construction { step } => self.step(*step, StepNeed::Plane),
      PlaneRef::Face { face } => self.face(face),
    }
  }

  fn axis(&mut self, axis: &AxisRef) {
    match axis {
      AxisRef::Origin { .. } => {}
      AxisRef::Construction { step } => self.step(*step, StepNeed::Axis),
      AxisRef::Edge { edge } => self.edge(edge),
      AxisRef::SketchLine { sketch, .. } => self.step(*sketch, StepNeed::Sketch),
    }
  }

  fn extent(&mut self, extent: &Extent) {
    match extent {
      Extent::Distance { .. } | Extent::ThroughAll => {}
      Extent::ToObject { target } => match target {
        ExtentTarget::Face { face } => self.face(face),
        ExtentTarget::Plane { plane } => self.plane(plane),
        ExtentTarget::Body { body } => self.body(*body),
      },
    }
  }

  fn path(&mut self, path: &PathRef) {
    self.step(path.sketch, StepNeed::Sketch);
  }

  fn operation(&mut self, operation: &Operation) {
    match operation {
      Operation::NewBody => {}
      Operation::Join { target } | Operation::Cut { target } | Operation::Intersect { target } => self.body(*target),
    }
  }
}

/// Implemented by the payload of every kind of step.
pub trait StepPayload {
  /// Adds everything the step refers to.
  fn collect(&self, collector: &mut Collector);
}

impl StepPayload for SketchStep {
  fn collect(&self, c: &mut Collector) {
    c.plane(&self.plane);
    self.projected_edges.iter().for_each(|edge| c.edge(edge));
    c.items(self.bindings.len());
  }
}

impl StepPayload for ExtrudeStep {
  fn collect(&self, c: &mut Collector) {
    self.profiles.iter().for_each(|profile| c.profile(profile));
    c.extent(&self.extent);
    c.operation(&self.operation);
  }
}

impl StepPayload for RevolveStep {
  fn collect(&self, c: &mut Collector) {
    self.profiles.iter().for_each(|profile| c.profile(profile));
    c.axis(&self.axis);
    c.operation(&self.operation);
  }
}

impl StepPayload for SweepStep {
  fn collect(&self, c: &mut Collector) {
    c.profile(&self.profile);
    c.path(&self.path);
    c.operation(&self.operation);
  }
}

impl StepPayload for LoftStep {
  fn collect(&self, c: &mut Collector) {
    self.profiles.iter().for_each(|profile| c.profile(profile));
    c.operation(&self.operation);
  }
}

impl StepPayload for EdgeDressUp {
  fn collect(&self, c: &mut Collector) {
    c.body(self.body);
    self.edges.iter().for_each(|edge| c.edge(edge));
  }
}

impl StepPayload for ShellStep {
  fn collect(&self, c: &mut Collector) {
    c.body(self.body);
    self.open_faces.iter().for_each(|face| c.face(face));
  }
}

impl StepPayload for HoleStep {
  fn collect(&self, c: &mut Collector) {
    c.body(self.body);
    c.face(&self.face);
    c.items(self.centers.len());
  }
}

impl StepPayload for DraftStep {
  fn collect(&self, c: &mut Collector) {
    c.body(self.body);
    self.faces.iter().for_each(|face| c.face(face));
    c.axis(&self.pull);
    c.plane(&self.neutral_plane);
  }
}

impl StepPayload for MirrorStep {
  fn collect(&self, c: &mut Collector) {
    c.bodies(&self.bodies);
    self.features.iter().for_each(|&step| c.step(step, StepNeed::Feature));
    c.plane(&self.plane);
  }
}

impl StepPayload for PatternStep {
  fn collect(&self, c: &mut Collector) {
    c.bodies(&self.bodies);
    self.features.iter().for_each(|&step| c.step(step, StepNeed::Feature));
    match &self.pattern {
      PatternKind::Rectangular {
        direction_a,
        direction_b,
        ..
      } => {
        c.axis(direction_a);
        direction_b.iter().for_each(|direction| c.axis(direction));
      }
      PatternKind::AlongPath { path, .. } => c.path(path),
      PatternKind::Circular { axis, .. } => c.axis(axis),
    }
  }
}

impl StepPayload for MoveStep {
  fn collect(&self, c: &mut Collector) {
    c.bodies(&self.bodies);
    self.rotation.iter().for_each(|rotation| c.axis(&rotation.axis));
  }
}

impl StepPayload for ScaleStep {
  fn collect(&self, c: &mut Collector) {
    c.bodies(&self.bodies);
    if let ScaleCentre::Face { face } = &self.centre {
      c.face(face);
    }
  }
}

impl StepPayload for CombineStep {
  fn collect(&self, c: &mut Collector) {
    c.body(self.target);
    c.bodies(&self.tools);
  }
}

impl StepPayload for ConstructionPlaneStep {
  fn collect(&self, c: &mut Collector) {
    match &self.definition {
      PlaneDefinition::Offset { base, .. } => c.plane(base),
      PlaneDefinition::Angled { base, axis, .. } => {
        c.plane(base);
        c.axis(axis);
      }
      PlaneDefinition::ThroughPoints { .. } => {}
    }
  }
}

impl StepPayload for ConstructionAxisStep {
  fn collect(&self, c: &mut Collector) {
    match &self.definition {
      AxisDefinition::ThroughPoints { .. } => {}
      AxisDefinition::Edge { edge } => c.edge(edge),
    }
  }
}

impl StepPayload for ImportedStep {
  fn collect(&self, c: &mut Collector) {
    c.found.produces.push(self.body);
  }
}
