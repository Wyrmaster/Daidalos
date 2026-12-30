//! Changing sketch steps in the document (the commands of sketch mode).

use std::collections::BTreeMap;

use daidalos_model::document::{
  DimensionBinding, Document, EdgeRef, Expression, PlaneRef, SketchStep, StepId, StepKind,
};
use daidalos_sketch::{Constraint, Sketch, SketchData};

use super::dimension::plan::expr_kind;
use crate::forms::expr::{ExprStatus, check_expression};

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

/// Removes an empty sketch, new or re-edited (a sketch that nothing is drawn in is not kept, AC-13.5). A sketch that
/// other steps use is refused: removing it would break them.
pub fn discard_sketch(document: &mut Document, step: StepId) -> EditResult<Option<StepId>> {
  if !document.dependents(step)?.is_empty() {
    return Err(EditError(
      "other steps use this sketch. Draw something in it, or delete those steps first".into(),
    ));
  }
  document.delete_step(step)?;
  Ok(None)
}

/// The constraints of the data that are dimensions.
fn dimension_slots(data: &SketchData) -> Vec<usize> {
  data
    .constraints
    .iter()
    .enumerate()
    .filter(|(_, constraint)| matches!(constraint, Some(Constraint::Dimension(_))))
    .map(|(index, _)| index)
    .collect()
}

/// Replaces the geometry of a sketch step; the expressions of dimensions that are still there stay.
pub fn set_sketch_data(document: &mut Document, step: StepId, data: SketchData) -> EditResult<()> {
  let kept: BTreeMap<usize, String> = bindings_of(document, step);
  set_sketch(document, step, data, &kept)
}

/// Replaces the geometry of a sketch step and the expressions of its dimensions (constraint index to text). An expression
/// of something that is not a dimension (any more) is dropped.
pub fn set_sketch(
  document: &mut Document,
  step: StepId,
  data: SketchData,
  expressions: &BTreeMap<usize, String>,
) -> EditResult<()> {
  if !matches!(document.step(step).map(|s| &s.kind), Some(StepKind::Sketch(_))) {
    return Err(EditError("The sketch no longer exists.".into()));
  }
  let slots = dimension_slots(&data);
  let bindings: Vec<DimensionBinding> = expressions
    .iter()
    .filter(|(index, _)| slots.contains(index))
    .filter_map(|(index, text)| {
      Some(DimensionBinding {
        constraint: *index,
        expression: Expression::new(text.clone())?,
      })
    })
    .collect();
  Ok(document.edit_step(step, |found| {
    if let StepKind::Sketch(sketch) = &mut found.kind {
      sketch.sketch = data;
      sketch.bindings = bindings;
    }
  })?)
}

/// Adds edges of bodies to the edges a sketch step projects; an edge that is projected already (same step, key and body) is
/// not added twice. Fails when there is nothing new.
pub fn add_projected_edges(document: &mut Document, step: StepId, edges: Vec<EdgeRef>) -> EditResult<()> {
  let known = projected_edges_of(document, step)?;
  let fresh: Vec<EdgeRef> = edges
    .into_iter()
    .filter(|edge| {
      !known
        .iter()
        .any(|old| (old.step, &old.key, old.body) == (edge.step, &edge.key, edge.body))
    })
    .collect();
  if fresh.is_empty() {
    return Err(EditError("That is projected already.".into()));
  }
  Ok(document.edit_step(step, |found| {
    if let StepKind::Sketch(sketch) = &mut found.kind {
      sketch.projected_edges.extend(fresh);
    }
  })?)
}

/// Takes the `index`th projected edge out of a sketch step; `key` is the key it had when it was chosen, so a position that
/// means another edge now (the list changed between a rebuild and the click) removes nothing.
pub fn remove_projected_edge(document: &mut Document, step: StepId, index: usize, key: &str) -> EditResult<()> {
  if projected_edges_of(document, step)?
    .get(index)
    .is_none_or(|edge| edge.key != key)
  {
    return Err(EditError("That projection no longer exists.".into()));
  }
  Ok(document.edit_step(step, |found| {
    if let StepKind::Sketch(sketch) = &mut found.kind {
      sketch.projected_edges.remove(index);
    }
  })?)
}

/// Whether the sketch step holds projected body edges (they make profiles without any drawn entity).
pub fn has_projected_edges(document: &Document, step: StepId) -> bool {
  projected_edges_of(document, step).is_ok_and(|edges| !edges.is_empty())
}

fn projected_edges_of(document: &Document, step: StepId) -> EditResult<Vec<EdgeRef>> {
  match document.step(step).map(|found| &found.kind) {
    Some(StepKind::Sketch(sketch)) => Ok(sketch.projected_edges.clone()),
    _ => Err(EditError("The sketch no longer exists.".into())),
  }
}

/// The expressions of the dimensions of a sketch step: constraint index to text.
pub fn bindings_of(document: &Document, step: StepId) -> BTreeMap<usize, String> {
  match document.step(step).map(|found| &found.kind) {
    Some(StepKind::Sketch(sketch)) => sketch
      .bindings
      .iter()
      .map(|binding| (binding.constraint, binding.expression.as_str().to_string()))
      .collect(),
    _ => BTreeMap::new(),
  }
}

/// Gives every bound dimension the value of its expression with the parameters of `document`; an expression that cannot be
/// evaluated keeps the value it has. Returns whether a value changed (the sketch then has to be solved again).
pub fn follow_parameters(sketch: &mut Sketch, bindings: &BTreeMap<usize, String>, document: &Document) -> bool {
  let mut changed = false;
  for (index, text) in bindings {
    let Some((id, dimension)) = sketch.constraints().find_map(|(id, constraint)| match constraint {
      Constraint::Dimension(dimension) if id.index() == *index => Some((id, *dimension)),
      _ => None,
    }) else {
      continue;
    };
    if let ExprStatus::Value(value) = check_expression(text, expr_kind(&dimension), document)
      && sketch.dimension_value(id).ok().flatten() != Some(value.base)
      && sketch.set_dimension_value(id, value.base).is_ok()
    {
      changed = true;
    }
  }
  changed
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

  fn document_with_parameter(value: &str) -> Document {
    let mut document = Document::new();
    document
      .set_parameter(daidalos_model::parameters::Parameter {
        name: "width".into(),
        expression: value.into(),
        unit: daidalos_model::expr::Unit::Mm,
        comment: String::new(),
      })
      .unwrap();
    document
  }

  fn line_sketch() -> (Sketch, daidalos_sketch::ConstraintId, daidalos_sketch::ConstraintId) {
    let mut sketch = Sketch::new();
    let (a, b) = (sketch.add_point(0.0, 0.0).unwrap(), sketch.add_point(5.0, 0.0).unwrap());
    let line = sketch.add_line(a, b).unwrap();
    let horizontal = sketch
      .add_constraint(daidalos_sketch::Orientation::Horizontal { a: line, b: None })
      .unwrap();
    let length = sketch
      .add_constraint(daidalos_sketch::Dimension::Length { line, value: 5.0 })
      .unwrap();
    assert_eq!(horizontal.index(), 0);
    (sketch, horizontal, length)
  }

  #[test]
  fn expressions_are_stored_with_the_dimensions_that_are_still_there_and_nothing_else() {
    let mut document = document_with_parameter("40 mm");
    let step = add_sketch(&mut document, PlaneRef::Origin { plane: OriginPlane::Xy }).unwrap();
    let (sketch, horizontal, length) = line_sketch();
    let wanted: BTreeMap<usize, String> = [
      (length.index(), "width / 2".to_string()),
      (horizontal.index(), "1".to_string()),
      (99, "2".to_string()),
    ]
    .into();
    set_sketch(&mut document, step, sketch.to_data(), &wanted).unwrap();
    assert_eq!(
      bindings_of(&document, step),
      BTreeMap::from([(length.index(), "width / 2".to_string())]),
      "a horizontal constraint and a missing one have no expression"
    );
    set_sketch_data(&mut document, step, sketch.to_data()).unwrap();
    assert_eq!(
      bindings_of(&document, step).len(),
      1,
      "geometry alone keeps the expressions"
    );
    let mut removed = sketch.clone();
    removed.remove_constraint(length).unwrap();
    set_sketch_data(&mut document, step, removed.to_data()).unwrap();
    assert!(
      bindings_of(&document, step).is_empty(),
      "the expression goes with its constraint"
    );
    assert!(document.step(step).is_some());
  }

  #[test]
  fn bound_dimensions_take_the_value_of_their_expression_and_a_bad_one_keeps_its_value() {
    let document = document_with_parameter("40 mm");
    let (mut sketch, _, length) = line_sketch();
    let mut bindings: BTreeMap<usize, String> = [(length.index(), "width / 2".to_string())].into();
    assert!(follow_parameters(&mut sketch, &bindings, &document));
    assert_eq!(sketch.dimension_value(length).unwrap(), Some(20.0));
    assert!(
      !follow_parameters(&mut sketch, &bindings, &document),
      "nothing changed the second time"
    );
    bindings.insert(length.index(), "missing * 2".into());
    assert!(!follow_parameters(&mut sketch, &bindings, &document));
    assert_eq!(sketch.dimension_value(length).unwrap(), Some(20.0));
    bindings.insert(77, "1".into());
    assert!(
      !follow_parameters(&mut sketch, &bindings, &document),
      "an index that is no constraint is skipped"
    );
  }
}
