//! Where the handles of the dialogs sit (FR-26): the world positions that the editors build their `HandleSpec`s from, found
//! from the references of the form (pure, no GTK). Everything is `None` when the thing cannot be placed yet (a pick that
//! is not made, a model that is not built): the handle is then left out.

use std::cell::RefCell;

use daidalos_kernel::Kernel;
use daidalos_model::document::{AxisRef, BodyId, Document, FaceRef, OriginAxis, PlaneRef, StepId};
use daidalos_model::rebuild::Model;
use glam::Vec3;

use super::candidates::line_ends;
use super::overlays::plane_of_ref;
use super::profiles::sketch_frame;

/// The corners of an axis-aligned box in mm.
pub type Bounds = ([f64; 3], [f64; 3]);

/// The bodies a bounding box was found for, and the box (kept because the kernel may be busy with the preview, and the
/// handle must not flicker).
pub type BoundsCache = RefCell<Option<(Vec<BodyId>, Bounds)>>;

/// What an editor may look at to place its handles.
pub struct HandleContext<'a> {
  /// The model of the last good preview and the step the form makes or edits.
  pub preview: Option<(&'a Model, StepId)>,
  /// The model that was on screen when the dialog opened: the bodies where they were before the step.
  pub base: Option<&'a Model>,
  pub cache: &'a BoundsCache,
}

impl HandleContext<'_> {
  /// The model with the newest datums (construction planes and axes of earlier steps).
  pub fn latest(&self) -> Option<&Model> {
    self.preview.map(|(model, _)| model).or(self.base)
  }

  /// The common bounding box of the bodies in the base model.
  pub fn bounds(&self, bodies: &[BodyId]) -> Option<Bounds> {
    if bodies.is_empty() {
      return None;
    }
    if let Some((held, bounds)) = self.cache.borrow().as_ref()
      && held == bodies
    {
      return Some(*bounds);
    }
    let found = bounds_of(bodies, self.base?)?;
    *self.cache.borrow_mut() = Some((bodies.to_vec(), found));
    Some(found)
  }

  /// The centre of the common bounding box of the bodies.
  pub fn centre(&self, bodies: &[BodyId]) -> Option<Vec3> {
    self.bounds(bodies).map(|bounds| centre_of(&bounds))
  }
}

pub fn to_vec(point: [f64; 3]) -> Vec3 {
  Vec3::from_array(point.map(|value| value as f32))
}

pub fn centre_of(bounds: &Bounds) -> Vec3 {
  to_vec(std::array::from_fn(|axis| (bounds.0[axis] + bounds.1[axis]) / 2.0))
}

/// The bounding box of the bodies (solids and meshes) in `model`; `None` while the kernel is busy or a body is missing.
fn bounds_of(bodies: &[BodyId], model: &Model) -> Option<Bounds> {
  // Never wait for the kernel on the UI thread while a preview runs; the tests share it between threads and wait.
  #[cfg(test)]
  let kernel = Kernel::lock();
  #[cfg(not(test))]
  let kernel = Kernel::try_lock()?;
  let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
  for body in bodies {
    let bounds = match (model.body(*body), model.meshes().get(body)) {
      (Some(shape), _) => kernel.bounding_box(shape).ok()?,
      (None, Some(mesh)) => mesh.bounds(),
      (None, None) => return None,
    };
    for axis in 0..3 {
      min[axis] = min[axis].min(bounds.min[axis]);
      max[axis] = max[axis].max(bounds.max[axis]);
    }
  }
  min[0].is_finite().then_some((min, max))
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
/// A unit vector across a line, the way an arrow at an edge leaves it.
pub fn across(direction: Vec3) -> Vec3 {
  let helper = if direction.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
  direction.cross(helper).normalize_or_zero()
}
