//! Where the handles of the dialogs sit (FR-26): the world positions that the editors build their `HandleSpec`s from, found
//! from the references of the form (pure, no GTK). Everything is `None` when the thing cannot be placed yet (a pick that
//! is not made, a model that is not built): the handle is then left out.

use daidalos_model::document::{AxisRef, Document, FaceRef, OriginAxis, PlaneRef, StepId};
use daidalos_model::rebuild::Model;
use glam::Vec3;

use super::candidates::line_ends;
use super::overlays::plane_of_ref;
use super::profiles::sketch_frame;

/// What an editor may look at to place its handles.
pub struct HandleContext<'a> {
  /// The model of the last good preview and the step the form makes or edits.
  pub preview: Option<(&'a Model, StepId)>,
  /// The model that was on screen when the dialog opened: the bodies where they were before the step.
  pub base: Option<&'a Model>,
}

impl HandleContext<'_> {
  /// The model with the newest datums (construction planes and axes of earlier steps).
  pub fn latest(&self) -> Option<&Model> {
    self.preview.map(|(model, _)| model).or(self.base)
  }
}

pub fn to_vec(point: [f64; 3]) -> Vec3 {
  Vec3::from_array(point.map(|value| value as f32))
}

/// A point of a line (or plane) and its unit direction (normal), in space.
pub type Line = (Vec3, Vec3);

fn origin_direction(axis: OriginAxis) -> Vec3 {
  match axis {
    OriginAxis::X => Vec3::X,
    OriginAxis::Y => Vec3::Y,
    OriginAxis::Z => Vec3::Z,
  }
}

/// The line an axis reference stands for. A straight edge is known by its hint (where it was when it was picked).
pub fn axis_line(document: &Document, axis: &AxisRef, model: Option<&Model>) -> Option<Line> {
  let line = match axis {
    AxisRef::Origin { axis } => (Vec3::ZERO, origin_direction(*axis)),
    AxisRef::Construction { step } => {
      let found = model?.axis_of(*step)?;
      (to_vec(found.origin), to_vec(found.direction))
    }
    AxisRef::SketchLine { sketch, entity } => {
      let frame = sketch_frame(document, model, *sketch)?;
      let (a, b) = line_ends(document, *sketch, *entity)?;
      let (a, b) = (frame.to_world(a.0, a.1).as_vec3(), frame.to_world(b.0, b.1).as_vec3());
      (a, b - a)
    }
    AxisRef::Edge { edge } => {
      let hint = edge.hint.as_ref()?;
      (to_vec(hint.centroid), to_vec(hint.normal?))
    }
  };
  let direction = line.1.normalize_or_zero();
  (direction != Vec3::ZERO).then_some((line.0, direction))
}

/// The point of the line that is nearest to `point`.
pub fn nearest_on(line: &Line, point: Vec3) -> Vec3 {
  line.0 + line.1 * (point - line.0).dot(line.1)
}

/// A point and the unit normal of a plane reference (a face by its hint).
pub fn plane_origin_normal(plane: &PlaneRef, model: Option<&Model>) -> Option<Line> {
  match plane {
    PlaneRef::Face { face } => face_anchor(face),
    other => {
      let found = plane_of_ref(other, model)?;
      Some((to_vec(found.origin), to_vec(found.normal).normalize_or_zero()))
    }
  }
}

/// The centroid of a face and its unit normal (a planar face), from the hint of the reference.
pub fn face_anchor(face: &FaceRef) -> Option<Line> {
  let hint = face.hint.as_ref()?;
  Some((to_vec(hint.centroid), to_vec(hint.normal?).normalize_or_zero()))
}
