//! Building blocks for the larger model tests (T-19): positioned rectangles, cuts, and a builder that adds many steps
//! at once.

use daidalos_sketch::{Dimension, Orientation, Position, Sketch};

use super::rebuild_support::{expr, only_profile};
use crate::document::{
  BodyId, DimensionBinding, DocumentBuilder, Extent, ExtrudeStep, Operation, OriginPlane, PlaneRef, ProfileRef,
  SketchStep, StepId, StepKind,
};
use crate::expr::Unit;
use crate::parameters::Parameter;

/// A rectangle with its lower left corner fixed at `(x, y)`; the constraints 5 and 6 are the width and height.
pub fn rectangle_at(x: f64, y: f64, width: f64, height: f64) -> Sketch {
  let mut sketch = Sketch::new();
  let corners = [(x, y), (x + width, y), (x + width, y + height), (x, y + height)];
  let points = corners.map(|(px, py)| sketch.add_point(px, py).unwrap());
  let lines: Vec<_> = (0..4)
    .map(|i| sketch.add_line(points[i], points[(i + 1) % 4]).unwrap())
    .collect();
  sketch.add_constraint(Position::Fix { point: points[0], x, y }).unwrap();
  for (line, horizontal) in lines.iter().zip([true, false, true, false]) {
    let orientation = if horizontal {
      Orientation::Horizontal { a: *line, b: None }
    } else {
      Orientation::Vertical { a: *line, b: None }
    };
    sketch.add_constraint(orientation).unwrap();
  }
  let sizes = [(lines[0], width), (lines[1], height)];
  for (line, value) in sizes {
    sketch.add_constraint(Dimension::Length { line, value }).unwrap();
  }
  sketch
}

/// A sketch step with a positioned rectangle on `plane`, its size bound to the expressions; returns the profile id.
pub fn rectangle_sketch(plane: PlaneRef, at: (f64, f64), size: (f64, f64), bound: (&str, &str)) -> (StepKind, u64) {
  let sketch = rectangle_at(at.0, at.1, size.0, size.1);
  let profile = only_profile(&sketch);
  let kind = StepKind::Sketch(SketchStep {
    plane,
    sketch: sketch.to_data(),
    bindings: vec![
      DimensionBinding {
        constraint: 5,
        expression: expr(bound.0),
      },
      DimensionBinding {
        constraint: 6,
        expression: expr(bound.1),
      },
    ],
    projected_edges: Vec::new(),
  });
  (kind, profile)
}

pub fn xy() -> PlaneRef {
  PlaneRef::Origin { plane: OriginPlane::Xy }
}

/// An extrude of one profile upward by `distance` with the operation.
pub fn extrude_of(sketch: StepId, profile: u64, distance: &str, operation: Operation) -> StepKind {
  StepKind::Extrude(ExtrudeStep {
    profiles: vec![ProfileRef { sketch, profile }],
    extent: Extent::Distance {
      distance: expr(distance),
    },
    symmetric: false,
    reverse: false,
    operation,
  })
}

pub fn cut(target: BodyId) -> Operation {
  Operation::Cut { target }
}

pub fn mm_parameter(name: &str, expression: &str) -> Parameter {
  Parameter {
    name: name.into(),
    expression: expression.into(),
    unit: Unit::Mm,
    comment: String::new(),
  }
}

/// A sketch with a rectangle and its extrude, added through the builder; returns both step ids.
pub fn add_pocket(
  builder: &mut DocumentBuilder,
  at: (f64, f64),
  size: (f64, f64),
  bound: (&str, &str),
  depth: &str,
  target: BodyId,
) -> (StepId, StepId) {
  let (kind, profile) = rectangle_sketch(xy(), at, size, bound);
  let sketch = builder.step(None, kind).unwrap();
  let extrude = builder
    .step(None, extrude_of(sketch, profile, depth, cut(target)))
    .unwrap();
  (sketch, extrude)
}
