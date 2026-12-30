//! What the list pickers of the feature dialogs offer (pure): bodies, planes, axes, paths and sketches of a document,
//! and the geometry of a sketch's lines and paths for the overlay. Faces and edges are never listed: they are picked in
//! the viewport.

use daidalos_model::document::{
  AxisRef, BodyKind, Document, OriginAxis, OriginPlane, PathRef, PlaneRef, Step, StepId, StepKind,
};
use daidalos_sketch::{EntityKind, Sketch};

use super::field::RefValue;

/// Points closer than this (mm) are the same point when curves are chained.
const JOIN_TOLERANCE: f64 = 1e-6;
/// Points per full circle when a path is drawn.
const CIRCLE_POINTS: usize = 48;

/// The solid bodies, by name.
pub fn bodies(document: &Document) -> Vec<(String, RefValue)> {
  document
    .bodies()
    .iter()
    .filter(|body| matches!(body.kind, BodyKind::Solid { .. }))
    .map(|body| (body.name.clone(), RefValue::Body(body.id)))
    .collect()
}

/// The origin planes and the construction planes.
pub fn planes(document: &Document) -> Vec<(String, RefValue)> {
  let origin = [
    (OriginPlane::Xy, "XY plane"),
    (OriginPlane::Xz, "XZ plane"),
    (OriginPlane::Yz, "YZ plane"),
  ]
  .map(|(plane, name)| (name.to_string(), RefValue::Plane(PlaneRef::Origin { plane })));
  let constructed = document
    .timeline()
    .iter()
    .filter(|step| matches!(step.kind, StepKind::ConstructionPlane(_)))
    .map(|step| {
      (
        step.name.clone(),
        RefValue::Plane(PlaneRef::Construction { step: step.id }),
      )
    });
  origin.into_iter().chain(constructed).collect()
}

/// The origin axes, the construction axes and every line of every sketch.
pub fn axes(document: &Document) -> Vec<(String, RefValue)> {
  let origin = [
    (OriginAxis::X, "X axis"),
    (OriginAxis::Y, "Y axis"),
    (OriginAxis::Z, "Z axis"),
  ]
  .map(|(axis, name)| (name.to_string(), RefValue::Axis(AxisRef::Origin { axis })));
  let mut found: Vec<(String, RefValue)> = origin.into();
  for step in document.timeline() {
    match &step.kind {
      StepKind::ConstructionAxis(_) => found.push((
        step.name.clone(),
        RefValue::Axis(AxisRef::Construction { step: step.id }),
      )),
      StepKind::Sketch(_) => found.extend(sketch_lines(step)),
      _ => {}
    }
  }
  found
}

fn sketch_lines(step: &Step) -> Vec<(String, RefValue)> {
  let Some(sketch) = sketch_of_step(step) else {
    return Vec::new();
  };
  sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Line { .. }))
    .map(|(id, entity)| {
      let note = if entity.construction { " (construction)" } else { "" };
      (
        format!("Line {} of {}{note}", id.index(), step.name),
        RefValue::Axis(AxisRef::SketchLine {
          sketch: step.id,
          entity: id.index(),
        }),
      )
    })
    .collect()
}

/// Every body, imported meshes included (what move and scale work on).
pub fn all_bodies(document: &Document) -> Vec<(String, RefValue)> {
  document
    .bodies()
    .iter()
    .map(|body| (body.name.clone(), RefValue::Body(body.id)))
    .collect()
}

/// The earlier extrusions, revolves, sweeps and lofts that cut into or joined a body: what a mirror or a pattern can repeat
/// (a feature that made a body of its own is repeated by repeating the body).
pub fn features(document: &Document) -> Vec<(String, RefValue)> {
  document
    .timeline()
    .iter()
    .filter(|step| repeatable(&step.kind))
    .map(|step| (step.name.clone(), RefValue::Feature(step.id)))
    .collect()
}

fn repeatable(kind: &StepKind) -> bool {
  use daidalos_model::document::Operation;
  let operation = match kind {
    StepKind::Extrude(step) => &step.operation,
    StepKind::Revolve(step) => &step.operation,
    StepKind::Sweep(step) => &step.operation,
    StepKind::Loft(step) => &step.operation,
    _ => return false,
  };
  *operation != Operation::NewBody
}

/// The origin, the one point that needs no body to pick it (corners are picked in the viewport).
pub fn origin_point() -> Vec<(String, RefValue)> {
  vec![("Origin".to_string(), RefValue::Point([0.0; 3]))]
}

/// The points that belong to curves, and the centres of circles.
fn curve_points_and_centres(sketch: &Sketch) -> (Vec<daidalos_sketch::EntityId>, Vec<daidalos_sketch::EntityId>) {
  let (mut used, mut centres) = (Vec::new(), Vec::new());
  for (_, entity) in sketch.entities() {
    match &entity.kind {
      EntityKind::Line { a, b } => used.extend([*a, *b]),
      EntityKind::Circle { center, .. } => centres.push(*center),
      EntityKind::Arc { center, start, end, .. } => used.extend([*center, *start, *end]),
      EntityKind::Ellipse { center, major, .. } => used.extend([*center, *major]),
      EntityKind::Spline { points, .. } => used.extend(points.iter().copied()),
      EntityKind::Point { .. } => {}
    }
  }
  (used, centres)
}

/// The positions in the sketch where holes can go: points that belong to no curve, and the centres of circles. In the
/// sketch's own coordinates.
pub fn drill_points(sketch: &Sketch) -> Vec<(f64, f64)> {
  let (used, centres) = curve_points_and_centres(sketch);
  sketch
    .entities()
    .filter(|(id, entity)| {
      matches!(entity.kind, EntityKind::Point { .. }) && (centres.contains(id) || !used.contains(id))
    })
    .filter_map(|(id, _)| sketch.point(id).ok())
    .collect()
}

/// The sketch steps that have at least one curve, by name (the list for a `RefKind::Sketch` field).
pub fn sketches(document: &Document) -> Vec<(String, RefValue)> {
  document
    .timeline()
    .iter()
    .filter(|step| sketch_of_step(step).is_some_and(|sketch| sketch.entity_count() > 0))
    .map(|step| (step.name.clone(), RefValue::Sketch(step.id)))
    .collect()
}

pub fn sketch_of_step(step: &Step) -> Option<Sketch> {
  let StepKind::Sketch(sketch) = &step.kind else {
    return None;
  };
  Sketch::from_data(&sketch.sketch).ok()
}

/// The two ends of a curve that can be part of a path (a closed circle has the same point twice).
struct Curve {
  entity: usize,
  start: (f64, f64),
  end: (f64, f64),
  closed: bool,
}

fn curves_of(sketch: &Sketch) -> Vec<Curve> {
  sketch
    .entities()
    .filter(|(_, entity)| !entity.construction)
    .filter_map(|(id, entity)| curve_of(sketch, id.index(), &entity.kind))
    .collect()
}

/// The ends of a line, an arc or a circle; other entities cannot be part of a path.
fn curve_of(sketch: &Sketch, entity: usize, kind: &EntityKind) -> Option<Curve> {
  let point = |id| sketch.point(id).ok();
  let (ends, closed) = match *kind {
    EntityKind::Line { a, b } => (point(a).zip(point(b)), false),
    EntityKind::Arc { start, end, .. } => (point(start).zip(point(end)), false),
    EntityKind::Circle { center, .. } => (point(center).zip(point(center)), true),
    _ => return None,
  };
  ends.map(|(start, end)| Curve {
    entity,
    start,
    end,
    closed,
  })
}

fn near(a: (f64, f64), b: (f64, f64)) -> bool {
  (a.0 - b.0).hypot(a.1 - b.1) <= JOIN_TOLERANCE
}

/// The index in `rest` of a curve that touches `at`, and the point at its other end.
fn touching(rest: &[Curve], at: (f64, f64)) -> Option<(usize, (f64, f64))> {
  rest.iter().enumerate().find_map(|(index, curve)| {
    if curve.closed {
      None
    } else if near(curve.start, at) {
      Some((index, curve.end))
    } else if near(curve.end, at) {
      Some((index, curve.start))
    } else {
      None
    }
  })
}

/// Groups curves into chains of curves that touch end to end, each in walking order (a circle is a chain of its own).
fn chains(mut rest: Vec<Curve>) -> Vec<Vec<usize>> {
  let mut found = Vec::new();
  while !rest.is_empty() {
    let first = rest.remove(0);
    let mut chain = vec![first.entity];
    if !first.closed {
      let mut tail = first.end;
      while let Some((index, other)) = touching(&rest, tail) {
        chain.push(rest.remove(index).entity);
        tail = other;
      }
      let mut head = first.start;
      while let Some((index, other)) = touching(&rest, head) {
        chain.insert(0, rest.remove(index).entity);
        head = other;
      }
    }
    found.push(chain);
  }
  found
}

/// The chains of curves of every sketch: one candidate per chain.
pub fn paths(document: &Document) -> Vec<(String, RefValue)> {
  let mut found = Vec::new();
  for step in document.timeline() {
    let Some(sketch) = sketch_of_step(step) else {
      continue;
    };
    let all = chains(curves_of(&sketch));
    let several = all.len() > 1;
    for (number, entities) in all.into_iter().enumerate() {
      let plural = if entities.len() == 1 { "" } else { "s" };
      let which = if several {
        format!(" {}", number + 1)
      } else {
        String::new()
      };
      found.push((
        format!("{} \u{b7} path{which} ({} curve{plural})", step.name, entities.len()),
        RefValue::Path(PathRef {
          sketch: step.id,
          entities,
        }),
      ));
    }
  }
  found
}

/// The chain of curves of a sketch that the curve `entity` belongs to (a click on a curve picks the path through it);
/// `None` for an entity that is no curve of a path.
pub fn path_through(document: &Document, sketch: StepId, entity: usize) -> Option<PathRef> {
  let built = sketch_of_step(document.step(sketch)?)?;
  let chain = chains(curves_of(&built))
    .into_iter()
    .find(|chain| chain.contains(&entity))?;
  Some(PathRef {
    sketch,
    entities: chain,
  })
}

/// The end points of a line of a sketch (in the sketch's own coordinates).
pub fn line_ends(document: &Document, sketch: StepId, entity: usize) -> Option<((f64, f64), (f64, f64))> {
  let sketch = sketch_of_step(document.step(sketch)?)?;
  let (_, found) = sketch.entities().find(|(id, _)| id.index() == entity)?;
  let EntityKind::Line { a, b } = found.kind else {
    return None;
  };
  Some((sketch.point(a).ok()?, sketch.point(b).ok()?))
}

/// Points along the curves of a path, in the sketch's own coordinates, for drawing it.
pub fn path_points(document: &Document, path: &PathRef) -> Vec<(f64, f64)> {
  let Some(sketch) = document.step(path.sketch).and_then(|step| sketch_of_step(step)) else {
    return Vec::new();
  };
  let mut points = Vec::new();
  for &index in &path.entities {
    if let Some((id, entity)) = sketch.entities().find(|(id, _)| id.index() == index) {
      points.extend(curve_points(&sketch, id, &entity.kind));
    }
  }
  points
}

fn curve_points(sketch: &Sketch, id: daidalos_sketch::EntityId, kind: &EntityKind) -> Vec<(f64, f64)> {
  let point = |point| sketch.point(point).ok();
  match *kind {
    EntityKind::Line { a, b } => point(a).into_iter().chain(point(b)).collect(),
    EntityKind::Circle { center, .. } => {
      let (Some(centre), Ok(radius)) = (point(center), sketch.radius(id)) else {
        return Vec::new();
      };
      (0..=CIRCLE_POINTS)
        .map(|step| {
          let angle = std::f64::consts::TAU * step as f64 / CIRCLE_POINTS as f64;
          (centre.0 + radius * angle.cos(), centre.1 + radius * angle.sin())
        })
        .collect()
    }
    EntityKind::Arc { center, start, end, .. } => match (point(center), point(start), point(end)) {
      (Some(centre), Some(from), Some(to)) => arc_points(centre, from, to),
      _ => Vec::new(),
    },
    _ => Vec::new(),
  }
}

/// A counter-clockwise arc from `from` to `to` about `centre`.
fn arc_points(centre: (f64, f64), from: (f64, f64), to: (f64, f64)) -> Vec<(f64, f64)> {
  let radius = (from.0 - centre.0).hypot(from.1 - centre.1);
  let start = (from.1 - centre.1).atan2(from.0 - centre.0);
  let mut sweep = (to.1 - centre.1).atan2(to.0 - centre.0) - start;
  if sweep <= 0.0 {
    sweep += std::f64::consts::TAU;
  }
  let steps = ((sweep / std::f64::consts::TAU) * CIRCLE_POINTS as f64).ceil().max(2.0) as usize;
  (0..=steps)
    .map(|step| {
      let angle = start + sweep * step as f64 / steps as f64;
      (centre.0 + radius * angle.cos(), centre.1 + radius * angle.sin())
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::forms::testkit::{Kit, rectangle_sketch};
  use daidalos_model::document::OriginPlane;

  #[test]
  fn planes_and_axes_start_with_the_origin_ones() {
    let document = Document::new();
    let planes = planes(&document);
    assert_eq!(planes.len(), 3);
    assert_eq!(planes[0].0, "XY plane");
    let axes = axes(&document);
    assert_eq!(
      axes.iter().map(|axis| axis.0.as_str()).collect::<Vec<_>>(),
      ["X axis", "Y axis", "Z axis"]
    );
  }

  #[test]
  fn the_lines_of_a_sketch_are_axis_candidates_and_its_curves_make_one_closed_chain() {
    let mut kit = Kit::new();
    let sketch = kit.add(rectangle_sketch(OriginPlane::Xy, (0.0, 0.0), (10.0, 5.0)), "Rect");
    let axes = axes(&kit.document);
    assert_eq!(axes.len(), 3 + 4, "four lines");
    assert!(axes[3].0.starts_with("Line "), "{}", axes[3].0);
    let paths = paths(&kit.document);
    assert_eq!(paths.len(), 1);
    let RefValue::Path(path) = &paths[0].1 else {
      panic!("a path");
    };
    assert_eq!((path.sketch, path.entities.len()), (sketch, 4));
    assert!(paths[0].0.contains("4 curves"), "{}", paths[0].0);
    assert_eq!(sketches(&kit.document).len(), 1);
    assert!(path_points(&kit.document, path).len() >= 8);
    let ends = line_ends(&kit.document, sketch, 4);
    assert!(ends.is_some() || line_ends(&kit.document, sketch, 5).is_some());
  }

  #[test]
  fn curves_that_do_not_touch_are_separate_paths_and_a_circle_stands_alone() {
    let found = chains(vec![
      Curve {
        entity: 1,
        start: (0.0, 0.0),
        end: (1.0, 0.0),
        closed: false,
      },
      Curve {
        entity: 2,
        start: (5.0, 5.0),
        end: (6.0, 5.0),
        closed: false,
      },
      Curve {
        entity: 3,
        start: (2.0, 0.0),
        end: (1.0, 0.0),
        closed: false,
      },
      Curve {
        entity: 4,
        start: (0.0, 0.0),
        end: (0.0, 0.0),
        closed: true,
      },
    ]);
    assert_eq!(found, vec![vec![1, 3], vec![2], vec![4]]);
  }

  #[test]
  fn a_chain_grows_at_both_ends() {
    let curve = |entity, start, end| Curve {
      entity,
      start,
      end,
      closed: false,
    };
    let found = chains(vec![
      curve(1, (1.0, 0.0), (2.0, 0.0)),
      curve(2, (2.0, 0.0), (3.0, 0.0)),
      curve(3, (0.0, 0.0), (1.0, 0.0)),
    ]);
    assert_eq!(found, vec![vec![3, 1, 2]]);
  }
}
