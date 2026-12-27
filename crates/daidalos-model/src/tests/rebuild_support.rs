//! Documents and helpers for the rebuild tests.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use daidalos_kernel::Kernel;
use daidalos_sketch::{Dimension, Orientation, Position, ProfileOptions, Sketch};

use crate::document::{
  BodyId, BodyKind, DimensionBinding, Document, EdgeDressUp, EdgeRef, Expression, Extent, ExtrudeStep, FaceRef,
  GeometryKind, HoleDepth, HoleKind, HoleStep, Operation, OriginPlane, PlaneRef, ProfileRef, SketchStep, StepId,
  StepKind,
};
use crate::naming::BodyTopology;
use crate::parameters::Parameter;
use crate::rebuild::{Engine, Model};

pub fn expr(text: &str) -> Expression {
  Expression::new(text).unwrap()
}

pub fn set(document: &mut Document, name: &str, text: &str) {
  let parameter = Parameter {
    name: name.into(),
    expression: text.into(),
    unit: crate::expr::Unit::Mm,
    comment: String::new(),
  };
  document.set_parameter(parameter).unwrap();
}

/// A rectangle from the origin: corner fixed, sides axis parallel, width and height as dimensions (constraints 5, 6).
pub fn rectangle(width: f64, height: f64) -> Sketch {
  let mut sketch = Sketch::new();
  let points = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)].map(|(x, y)| sketch.add_point(x, y).unwrap());
  let lines: Vec<_> = (0..4)
    .map(|i| sketch.add_line(points[i], points[(i + 1) % 4]).unwrap())
    .collect();
  sketch
    .add_constraint(Position::Fix {
      point: points[0],
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  for (line, horizontal) in lines.iter().zip([true, false, true, false]) {
    let constraint = if horizontal {
      Orientation::Horizontal { a: *line, b: None }
    } else {
      Orientation::Vertical { a: *line, b: None }
    };
    sketch.add_constraint(constraint).unwrap();
  }
  sketch
    .add_constraint(Dimension::Length {
      line: lines[0],
      value: width,
    })
    .unwrap();
  sketch
    .add_constraint(Dimension::Length {
      line: lines[1],
      value: height,
    })
    .unwrap();
  sketch
}

/// The id of the one profile of a sketch.
pub fn only_profile(sketch: &Sketch) -> u64 {
  let profiles = sketch.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), 1);
  profiles[0].id.value()
}

pub fn rectangle_step(plane: PlaneRef, width: &str, height: &str) -> (StepKind, u64) {
  let sketch = rectangle(40.0, 20.0);
  let id = only_profile(&sketch);
  let kind = StepKind::Sketch(SketchStep {
    plane,
    sketch: sketch.to_data(),
    bindings: vec![
      DimensionBinding {
        constraint: 5,
        expression: expr(width),
      },
      DimensionBinding {
        constraint: 6,
        expression: expr(height),
      },
    ],
    projected_edges: Vec::new(),
  });
  (kind, id)
}

pub fn extrude(sketch: StepId, profile: u64, distance: &str, operation: Operation) -> StepKind {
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

/// A 40 x 20 plate of thickness `depth` (parameters `width`, `height`, `depth`): sketch, extrude and its body.
pub struct Plate {
  pub document: Document,
  pub sketch: StepId,
  pub extrude: StepId,
  pub body: BodyId,
  pub profile: u64,
}

pub fn plate() -> Plate {
  let mut document = Document::new();
  set(&mut document, "width", "40 mm");
  set(&mut document, "height", "20 mm");
  set(&mut document, "depth", "10 mm");
  let (kind, profile) = rectangle_step(PlaneRef::Origin { plane: OriginPlane::Xy }, "width", "height");
  let sketch = document.add_step(None, kind).unwrap();
  let extrude_step = document
    .add_step(None, extrude(sketch, profile, "depth", Operation::NewBody))
    .unwrap();
  let body = document
    .add_body(
      None,
      BodyKind::Solid {
        created_by: extrude_step,
      },
    )
    .unwrap();
  Plate {
    document,
    sketch,
    extrude: extrude_step,
    body,
    profile,
  }
}

pub fn rebuild(engine: &Engine, document: &Document) -> Arc<Model> {
  engine.rebuild_blocking(Arc::new(document.clone()), &AtomicBool::new(false), &mut |_| {})
}

pub fn volume(model: &Model, body: BodyId) -> f64 {
  let kernel = Kernel::lock();
  kernel.volume(model.body(body).expect("the body exists")).unwrap()
}

/// Runs `action` with the topology of a body of the model.
pub fn with_topology<T>(model: &Model, body: BodyId, action: impl FnOnce(&BodyTopology) -> T) -> T {
  let kernel = Kernel::lock();
  let shape = model.body(body).expect("the body exists");
  action(&BodyTopology::new(&kernel, shape))
}

/// References to the four vertical (parallel to z) edges of a body.
pub fn vertical_edges(model: &Model, body: BodyId, step: StepId) -> Vec<EdgeRef> {
  with_topology(model, body, |topology| {
    let edges = topology.edges().unwrap();
    (0..edges.len())
      .filter(|&index| {
        let edge = &edges[index];
        edge.kind == Some(GeometryKind::Line) && edge.normal.is_some_and(|n| n[2].abs() > 0.999)
      })
      .map(|index| topology.edge_ref(step, Some(body), index).unwrap())
      .collect()
  })
}

/// A reference to the planar face that looks up (+z).
pub fn top_face(model: &Model, body: BodyId, step: StepId) -> FaceRef {
  with_topology(model, body, |topology| {
    let index = topology
      .faces()
      .unwrap()
      .iter()
      .position(|face| face.normal.is_some_and(|n| n[2] > 0.999))
      .unwrap();
    topology.face_ref(step, Some(body), index).unwrap()
  })
}

pub fn fillet_step(body: BodyId, edges: Vec<EdgeRef>, size: &str) -> StepKind {
  StepKind::Fillet(EdgeDressUp {
    body,
    edges,
    size: expr(size),
  })
}

pub fn hole_step(body: BodyId, face: FaceRef, diameter: &str) -> StepKind {
  StepKind::Hole(HoleStep {
    body,
    face,
    centers: vec![[expr("0 mm"), expr("0 mm")]],
    diameter: expr(diameter),
    head: HoleKind::Simple,
    depth: HoleDepth::Through,
  })
}
