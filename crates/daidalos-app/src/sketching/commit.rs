//! Changing sketch steps in the document (the commands of sketch mode).

use daidalos_model::document::{Document, PlaneRef, SketchStep, StepId, StepKind};
use daidalos_sketch::{Sketch, SketchData};

use crate::session::{EditError, EditResult};

/// A new, empty sketch on `plane`; returns its step.
pub fn add_sketch(document: &mut Document, plane: PlaneRef) -> EditResult<StepId> {
  let step = SketchStep {
    plane,
    sketch: Sketch::new().to_data(),
    bindings: Vec::new(),
    projected_edges: Vec::new(),
  };
  Ok(document.add_step(None, StepKind::Sketch(step))?)
}

/// Replaces the geometry of a sketch step.
pub fn set_sketch_data(document: &mut Document, step: StepId, data: SketchData) -> EditResult<()> {
  if !matches!(document.step(step).map(|s| &s.kind), Some(StepKind::Sketch(_))) {
    return Err(EditError("The sketch no longer exists.".into()));
  }
  Ok(document.edit_step(step, |found| {
    if let StepKind::Sketch(sketch) = &mut found.kind {
      sketch.sketch = data;
    }
  })?)
}

/// The sketch of a step and the plane it lies on.
pub fn load(document: &Document, step: StepId) -> Option<(Sketch, PlaneRef)> {
  let StepKind::Sketch(found) = &document.step(step)?.kind else {
    return None;
  };
  Some((Sketch::from_data(&found.sketch).ok()?, found.plane.clone()))
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::document::OriginPlane;

  #[test]
  fn a_sketch_is_added_filled_and_loaded_back() {
    let mut document = Document::new();
    let step = add_sketch(&mut document, PlaneRef::Origin { plane: OriginPlane::Xy }).unwrap();
    let mut sketch = Sketch::new();
    let (a, b) = (sketch.add_point(0.0, 0.0).unwrap(), sketch.add_point(5.0, 0.0).unwrap());
    sketch.add_line(a, b).unwrap();
    set_sketch_data(&mut document, step, sketch.to_data()).unwrap();
    let (loaded, plane) = load(&document, step).unwrap();
    assert_eq!(loaded.to_data(), sketch.to_data());
    assert_eq!(plane, PlaneRef::Origin { plane: OriginPlane::Xy });
  }

  #[test]
  fn other_steps_and_missing_steps_are_refused() {
    let mut document = Document::new();
    assert!(set_sketch_data(&mut document, StepId(9), Sketch::new().to_data()).is_err());
    assert!(load(&document, StepId(9)).is_none());
  }
}
