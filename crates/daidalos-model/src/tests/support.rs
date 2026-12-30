use std::f64::consts::PI;

use crate::document::{
  Document, Expression, Extent, ExtrudeStep, Operation, OriginPlane, PlaneRef, ProfileRef, SketchStep, StepId, StepKind,
};
use crate::expr::{ExprResult, NameValue, Quantity, evaluate, parse};
use crate::parameters::Parameter;
use daidalos_sketch::{Dimension, Position, Sketch};

pub fn eval(text: &str) -> ExprResult<Quantity> {
  evaluate(&parse(text)?, &|_| NameValue::Missing)
}

pub fn mm(text: &str) -> f64 {
  let quantity = eval(text).unwrap();
  assert_eq!(quantity.dimension, crate::expr::Dimension::LENGTH, "{text}");
  quantity.value
}

pub fn number(text: &str) -> f64 {
  let quantity = eval(text).unwrap();
  assert!(quantity.dimension.is_none(), "{text}");
  quantity.value
}

pub fn close(a: f64, b: f64) -> bool {
  (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

pub const DEG: f64 = PI / 180.0;

pub fn parameter(name: &str, expression: &str, unit: crate::expr::Unit) -> Parameter {
  Parameter {
    name: name.into(),
    expression: expression.into(),
    unit,
    comment: String::new(),
  }
}

pub fn expression(text: &str) -> Expression {
  Expression::new(text).unwrap()
}

pub fn sketch_kind() -> StepKind {
  let mut sketch = Sketch::new();
  let a = sketch.add_point(0.0, 0.0).unwrap();
  let b = sketch.add_point(10.0, 0.0).unwrap();
  let line = sketch.add_line(a, b).unwrap();
  sketch
    .add_constraint(Position::Fix {
      point: a,
      x: 0.0,
      y: 0.0,
    })
    .unwrap();
  sketch.add_constraint(Dimension::Length { line, value: 10.0 }).unwrap();
  StepKind::Sketch(SketchStep {
    plane: PlaneRef::Origin { plane: OriginPlane::Xy },
    sketch: sketch.to_data(),
    bindings: Vec::new(),
    projected_edges: Vec::new(),
  })
}

pub fn extrude_kind(sketch: StepId) -> StepKind {
  StepKind::Extrude(ExtrudeStep {
    profiles: vec![ProfileRef { sketch, profile: 7 }],
    extent: Extent::Distance {
      distance: expression("height"),
    },
    symmetric: false,
    reverse: false,
    operation: Operation::NewBody,
  })
}

/// A sketch, an extrude, a body and two parameters.
pub fn sample_document() -> Document {
  let mut document = Document::new();
  document
    .set_parameter(parameter("width", "40 mm", crate::expr::Unit::Mm))
    .unwrap();
  document
    .set_parameter(parameter("height", "width / 2", crate::expr::Unit::Mm))
    .unwrap();
  let sketch = document.add_step(None, sketch_kind()).unwrap();
  let extrude = document.add_step(None, extrude_kind(sketch)).unwrap();
  document
    .add_body(None, crate::document::BodyKind::Solid { created_by: extrude })
    .unwrap();
  document
}

fn edge(step: StepId) -> crate::document::EdgeRef {
  crate::document::EdgeRef {
    step,
    key: "e1".into(),
    body: None,
    hint: Some(crate::document::GeometryHint {
      centroid: [1.0, 2.0, 3.0],
      measure: 4.0,
      normal: None,
      kind: Some(crate::document::GeometryKind::Line),
    }),
  }
}

fn face(step: StepId) -> crate::document::FaceRef {
  crate::document::FaceRef {
    step,
    key: "f1".into(),
    body: None,
    hint: None,
  }
}

fn xyz(a: &str, b: &str, c: &str) -> [Expression; 3] {
  [expression(a), expression(b), expression(c)]
}

/// A document with at least one step of every kind of step, and the variants of the nested enums.
pub fn every_kind_document() -> Document {
  use crate::document::*;
  let mut d = Document::new();
  let xy = PlaneRef::Origin { plane: OriginPlane::Xy };
  let sketch = d.add_step(None, sketch_kind()).unwrap();
  let plane = d
    .add_step(
      None,
      StepKind::ConstructionPlane(ConstructionPlaneStep {
        definition: PlaneDefinition::Offset {
          base: xy.clone(),
          distance: expression("5 mm"),
        },
      }),
    )
    .unwrap();
  let axis = d
    .add_step(
      None,
      StepKind::ConstructionAxis(ConstructionAxisStep {
        definition: AxisDefinition::ThroughPoints {
          points: [xyz("0", "0", "0"), xyz("0", "0", "1 mm")],
        },
      }),
    )
    .unwrap();
  let extrude = d.add_step(None, extrude_kind(sketch)).unwrap();
  let body = d.add_body(None, BodyKind::Solid { created_by: extrude }).unwrap();
  let profile = ProfileRef { sketch, profile: 7 };
  let path = PathRef {
    sketch,
    entities: vec![2],
  };
  let to_object = |target: ExtentTarget| {
    StepKind::Extrude(ExtrudeStep {
      profiles: vec![profile],
      extent: Extent::ToObject { target },
      symmetric: true,
      reverse: false,
      operation: Operation::Cut { target: body },
    })
  };
  for target in [
    ExtentTarget::Face { face: face(extrude) },
    ExtentTarget::Plane {
      plane: PlaneRef::Construction { step: plane },
    },
    ExtentTarget::Body { body },
  ] {
    d.add_step(None, to_object(target)).unwrap();
  }
  d.add_step(
    None,
    StepKind::Extrude(ExtrudeStep {
      profiles: vec![profile],
      extent: Extent::ThroughAll,
      symmetric: false,
      reverse: false,
      operation: Operation::Join { target: body },
    }),
  )
  .unwrap();
  let kinds = vec![
    StepKind::Revolve(RevolveStep {
      profiles: vec![profile],
      axis: AxisRef::Construction { step: axis },
      angle: expression("90 deg"),
      operation: Operation::NewBody,
    }),
    StepKind::Sweep(SweepStep {
      profile,
      path: path.clone(),
      frame: SweepFrame::CorrectedFrenet,
      operation: Operation::Intersect { target: body },
    }),
    StepKind::Loft(LoftStep {
      profiles: vec![profile, profile],
      mode: LoftMode::Ruled,
      operation: Operation::NewBody,
    }),
    StepKind::Fillet(EdgeDressUp {
      body,
      edges: vec![edge(extrude)],
      size: expression("1 mm"),
    }),
    StepKind::Chamfer(EdgeDressUp {
      body,
      edges: vec![edge(extrude)],
      size: expression("0.5 mm"),
    }),
    StepKind::Shell(ShellStep {
      body,
      open_faces: vec![face(extrude)],
      thickness: expression("1 mm"),
    }),
    StepKind::Hole(HoleStep {
      body,
      face: face(extrude),
      centers: vec![[expression("1 mm"), expression("2 mm")]],
      diameter: expression("3 mm"),
      head: HoleKind::Countersink {
        head_diameter: expression("6 mm"),
        angle: expression("90 deg"),
      },
      depth: HoleDepth::Through,
    }),
    StepKind::Hole(HoleStep {
      body,
      face: face(extrude),
      centers: Vec::new(),
      diameter: expression("3 mm"),
      head: HoleKind::Counterbore {
        head_diameter: expression("6 mm"),
        head_depth: expression("2 mm"),
      },
      depth: HoleDepth::Distance {
        depth: expression("4 mm"),
      },
    }),
    StepKind::Draft(DraftStep {
      body,
      faces: vec![face(extrude)],
      pull: AxisRef::Origin { axis: OriginAxis::Z },
      neutral_plane: xy.clone(),
      angle: expression("2 deg"),
    }),
    StepKind::Mirror(MirrorStep {
      bodies: vec![body],
      features: vec![extrude],
      plane: xy,
    }),
    StepKind::Pattern(PatternStep {
      bodies: vec![body],
      features: vec![extrude],
      pattern: PatternKind::Rectangular {
        direction_a: AxisRef::Origin { axis: OriginAxis::X },
        count_a: expression("3"),
        spacing_a: expression("10 mm"),
        direction_b: Some(AxisRef::SketchLine { sketch, entity: 2 }),
        count_b: expression("2"),
        spacing_b: expression("5 mm"),
      },
    }),
    StepKind::Pattern(PatternStep {
      bodies: vec![body],
      features: Vec::new(),
      pattern: PatternKind::Circular {
        axis: AxisRef::Edge { edge: edge(extrude) },
        count: expression("6"),
        angle: expression("360 deg"),
      },
    }),
    StepKind::Pattern(PatternStep {
      bodies: Vec::new(),
      features: vec![extrude],
      pattern: PatternKind::AlongPath {
        path,
        count: expression("4"),
        distance: Some(expression("20 mm")),
      },
    }),
    StepKind::Move(MoveStep {
      bodies: vec![body],
      translation: xyz("1 mm", "2 mm", "3 mm"),
      rotation: Some(RotationSpec {
        axis: AxisRef::Origin { axis: OriginAxis::Y },
        angle: expression("10 deg"),
      }),
      copy: true,
    }),
    StepKind::Scale(ScaleStep {
      bodies: vec![body],
      factor: expression("1.5"),
      centre: crate::document::ScaleCentre::Origin,
      factors: None,
    }),
    StepKind::Combine(CombineStep {
      target: body,
      tools: vec![body],
      operation: BooleanOp::Cut,
      keep_tools: true,
    }),
    StepKind::ConstructionPlane(ConstructionPlaneStep {
      definition: PlaneDefinition::ThroughPoints {
        points: [xyz("0", "0", "0"), xyz("1 mm", "0", "0"), xyz("0", "1 mm", "0")],
      },
    }),
    StepKind::ConstructionPlane(ConstructionPlaneStep {
      definition: PlaneDefinition::Angled {
        base: PlaneRef::Face { face: face(extrude) },
        axis: AxisRef::Construction { step: axis },
        angle: expression("15 deg"),
      },
    }),
    StepKind::ConstructionAxis(ConstructionAxisStep {
      definition: AxisDefinition::Edge { edge: edge(extrude) },
    }),
  ];
  for kind in kinds {
    d.add_step(None, kind).unwrap();
  }
  d.add_imported_step(None, "part1.step".into()).unwrap();
  let mut projected = sketch_kind();
  if let StepKind::Sketch(step) = &mut projected {
    step.projected_edges = vec![edge(extrude)];
    step.plane = PlaneRef::Construction { step: plane };
    step.bindings = vec![DimensionBinding {
      constraint: 1,
      expression: expression("width"),
    }];
  }
  d.add_step(None, projected).unwrap();
  let last = d.timeline().last().unwrap().id;
  d.set_rollback(Some(last)).unwrap();
  d
}
