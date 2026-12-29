//! Demo documents for `daidalos --demo <name>`: a document built in code and rebuilt, so the viewport can be used
//! before file open exists (T-42): `bracket`, `block`, `sketch`, `solids` (the sketches of the solid feature dialogs, T-38)
//! and `heavy` (the benchmark scene of T-33).

use std::fmt::Display;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use daidalos_kernel::Kernel;
use daidalos_model::document::{
  BodyId, BodyKind, ConstructionPlaneStep, DimensionBinding, Document, DocumentBuilder, EdgeDressUp, EdgeRef,
  Expression, Extent, ExtrudeStep, FaceRef, GeometryKind, HoleDepth, HoleKind, HoleStep, Operation, OriginPlane,
  PlaneDefinition, PlaneRef, ProfileRef, SketchStep, StepId, StepKind,
};
use daidalos_model::expr::Unit;
use daidalos_model::naming::BodyTopology;
use daidalos_model::parameters::Parameter;
use daidalos_model::rebuild::{Engine, Model};
use daidalos_sketch::{Dimension, Orientation, Position, ProfileOptions, Sketch};

/// Names `--demo` accepts.
pub const DEMOS: [&str; 6] = ["bracket", "block", "heavy", "sketch", "solids", "parts"];

pub(super) type DemoResult<T> = Result<T, String>;

pub(super) trait Context<T> {
  fn context(self, what: &str) -> DemoResult<T>;
}

impl<T, E: Display> Context<T> for Result<T, E> {
  fn context(self, what: &str) -> DemoResult<T> {
    self.map_err(|error| format!("demo: {what}: {error}"))
  }
}

pub(super) fn expr(text: &str) -> DemoResult<Expression> {
  Expression::new(text).ok_or_else(|| format!("demo: bad expression '{text}'"))
}

pub(super) fn parameter(name: &str, expression: &str) -> Parameter {
  Parameter {
    name: name.into(),
    expression: expression.into(),
    unit: Unit::Mm,
    comment: String::new(),
  }
}

/// A rectangle with its lower left corner fixed; constraints 5 and 6 are width and height.
pub(crate) fn rectangle(x: f64, y: f64, width: f64, height: f64) -> DemoResult<Sketch> {
  let mut sketch = Sketch::new();
  let corners = [(x, y), (x + width, y), (x + width, y + height), (x, y + height)];
  let mut points = Vec::new();
  for (px, py) in corners {
    points.push(sketch.add_point(px, py).context("point")?);
  }
  let mut lines = Vec::new();
  for i in 0..4 {
    lines.push(sketch.add_line(points[i], points[(i + 1) % 4]).context("line")?);
  }
  sketch
    .add_constraint(Position::Fix { point: points[0], x, y })
    .context("fix")?;
  for (line, horizontal) in lines.iter().zip([true, false, true, false]) {
    let orientation = if horizontal {
      Orientation::Horizontal { a: *line, b: None }
    } else {
      Orientation::Vertical { a: *line, b: None }
    };
    sketch.add_constraint(orientation).context("orientation")?;
  }
  for (line, value) in [(lines[0], width), (lines[1], height)] {
    sketch
      .add_constraint(Dimension::Length { line, value })
      .context("length")?;
  }
  Ok(sketch)
}

/// Adds a rectangle sketch on XY and returns the step and its only profile.
pub(super) fn rectangle_step(
  builder: &mut DocumentBuilder,
  at: (f64, f64),
  size: (f64, f64),
  name: &str,
) -> DemoResult<(StepId, u64)> {
  let sketch = rectangle(at.0, at.1, size.0, size.1)?;
  let profiles = sketch.profiles(&ProfileOptions::default()).context("profiles")?;
  let profile = profiles.first().ok_or("demo: the rectangle has no profile")?.id.value();
  let bound = |constraint, value: f64| -> DemoResult<DimensionBinding> {
    Ok(DimensionBinding {
      constraint,
      expression: expr(&format!("{value} mm"))?,
    })
  };
  let step = StepKind::Sketch(SketchStep {
    plane: PlaneRef::Origin { plane: OriginPlane::Xy },
    sketch: sketch.to_data(),
    bindings: vec![bound(5, size.0)?, bound(6, size.1)?],
    projected_edges: Vec::new(),
  });
  let id = builder.step(Some(name.into()), step).context("sketch step")?;
  Ok((id, profile))
}

pub(super) fn extrude(sketch: StepId, profile: u64, distance: &str, operation: Operation) -> DemoResult<StepKind> {
  Ok(StepKind::Extrude(ExtrudeStep {
    profiles: vec![ProfileRef { sketch, profile }],
    extent: Extent::Distance {
      distance: expr(distance)?,
    },
    symmetric: false,
    reverse: false,
    operation,
  }))
}

pub(super) fn rebuild(engine: &Engine, document: &Document) -> Arc<Model> {
  engine.rebuild_blocking(Arc::new(document.clone()), &AtomicBool::new(false), &mut |_| {})
}

pub(super) fn built(model: &Model) -> DemoResult<()> {
  if model.is_complete() {
    Ok(())
  } else {
    Err(format!("demo: the rebuild failed: {:?}", model.reports()))
  }
}

/// References to the four edges parallel to Z.
fn vertical_edges(model: &Model, body: BodyId, step: StepId) -> DemoResult<Vec<EdgeRef>> {
  let kernel = Kernel::lock();
  let shape = model.body(body).ok_or("demo: the base body is missing")?;
  let topology = BodyTopology::new(&kernel, shape);
  let edges = topology.edges().context("edges")?;
  let mut found = Vec::new();
  for (index, edge) in edges.iter().enumerate() {
    if edge.kind == Some(GeometryKind::Line) && edge.normal.is_some_and(|n| n[2].abs() > 0.999) {
      found.push(topology.edge_ref(step, Some(body), index).context("edge reference")?);
    }
  }
  Ok(found)
}

/// A reference to the planar face that looks up.
pub(super) fn top_face(model: &Model, body: BodyId, step: StepId) -> DemoResult<FaceRef> {
  let kernel = Kernel::lock();
  let shape = model.body(body).ok_or("demo: the base body is missing")?;
  let topology = BodyTopology::new(&kernel, shape);
  let faces = topology.faces().context("faces")?;
  let index = faces
    .iter()
    .position(|face| face.normal.is_some_and(|n| n[2] > 0.999))
    .ok_or("demo: no top face")?;
  topology.face_ref(step, Some(body), index).context("face reference")
}

/// The document while it is built step by step; every stage rebuilds it so the next one can refer to the faces and
/// edges the earlier ones made.
struct Bracket {
  builder: DocumentBuilder,
  engine: Engine,
  body: BodyId,
}

impl Bracket {
  fn rebuilt(&self) -> DemoResult<Arc<Model>> {
    let model = rebuild(&self.engine, &self.builder.snapshot().context("document")?);
    built(&model)?;
    Ok(model)
  }

  fn step(&mut self, name: &str, kind: StepKind) -> DemoResult<StepId> {
    self.builder.step(Some(name.into()), kind).context(name)
  }

  /// The 80 x 40 x 6 plate.
  fn plate() -> DemoResult<(Self, StepId)> {
    let mut builder = Document::builder();
    for (name, text) in [
      ("thickness", "6 mm"),
      ("radius", "4 mm"),
      ("bore", "7 mm"),
      ("pocket", "3 mm"),
    ] {
      builder.parameter(parameter(name, text));
    }
    let (sketch, profile) = rectangle_step(&mut builder, (-40.0, -20.0), (80.0, 40.0), "Base sketch")?;
    let extruded = extrude(sketch, profile, "thickness", Operation::NewBody)?;
    let base = builder.step(Some("Base".into()), extruded).context("base")?;
    let body = builder
      .body(Some("Bracket".into()), BodyKind::Solid { created_by: base })
      .context("body")?;
    let bracket = Self {
      builder,
      engine: Engine::new(),
      body,
    };
    Ok((bracket, base))
  }

  /// Rounds the four vertical edges.
  fn round_corners(&mut self, base: StepId) -> DemoResult<StepId> {
    let model = self.rebuilt()?;
    let edges = vertical_edges(&model, self.body, base)?;
    let size = expr("radius")?;
    self.step(
      "Round corners",
      StepKind::Fillet(EdgeDressUp {
        body: self.body,
        edges,
        size,
      }),
    )
  }

  /// Two through holes in the top face.
  fn drill(&mut self, after: StepId) -> DemoResult<()> {
    let model = self.rebuilt()?;
    let face = top_face(&model, self.body, after)?;
    let centers = [-24, 24].map(|x| Ok([expr(&format!("{x} mm"))?, expr("0 mm")?]));
    let centers = centers.into_iter().collect::<DemoResult<Vec<_>>>()?;
    let hole = HoleStep {
      body: self.body,
      face,
      centers,
      diameter: expr("bore")?,
      head: HoleKind::Simple,
      depth: HoleDepth::Through,
    };
    self.step("Holes", StepKind::Hole(hole)).map(|_| ())
  }

  /// A square pocket in the bottom of the plate.
  fn pocket(&mut self) -> DemoResult<()> {
    let (sketch, profile) = rectangle_step(&mut self.builder, (-8.0, -8.0), (16.0, 16.0), "Pocket sketch")?;
    let cut = extrude(sketch, profile, "pocket", Operation::Cut { target: self.body })?;
    self.step("Pocket", cut).map(|_| ())
  }

  /// A 14 x 14 x 20 block beside the plate, as a second body.
  fn block(&mut self) -> DemoResult<()> {
    let (sketch, profile) = rectangle_step(&mut self.builder, (50.0, -7.0), (14.0, 14.0), "Block sketch")?;
    let extruded = extrude(sketch, profile, "20 mm", Operation::NewBody)?;
    let block = self.step("Block", extruded)?;
    let record = BodyKind::Solid { created_by: block };
    self.builder.body(Some("Block".into()), record).context("block body")?;
    Ok(())
  }
}

/// Plate with rounded corners, two through holes and a pocket, next to a block (a second body).
fn bracket() -> DemoResult<(Arc<Model>, Engine)> {
  let (mut bracket, base) = Bracket::plate()?;
  let rounded = bracket.round_corners(base)?;
  bracket.drill(rounded)?;
  bracket.pocket()?;
  bracket.block()?;
  let model = bracket.rebuilt()?;
  Ok((model, bracket.engine))
}

/// One sketch, one extrusion and one body: a 40 x 20 x 5 mm block (4000 mm3), a parameter `height` and a spare
/// parameter `spare` that nothing uses.
fn block() -> DemoResult<(Arc<Model>, Engine)> {
  let mut builder = Document::builder();
  builder.parameter(parameter("height", "5 mm"));
  builder.parameter(parameter("spare", "2 mm"));
  let (sketch, profile) = rectangle_step(&mut builder, (-20.0, -10.0), (40.0, 20.0), "Block sketch")?;
  let extruded = extrude(sketch, profile, "height", Operation::NewBody)?;
  let step = builder
    .step(Some("Block extrude".into()), extruded)
    .context("extrude")?;
  builder
    .body(Some("Block".into()), BodyKind::Solid { created_by: step })
    .context("body")?;
  let engine = Engine::new();
  let model = rebuild(&engine, &builder.snapshot().context("document")?);
  built(&model)?;
  Ok((model, engine))
}

/// A 40 x 20 x 10 mm block centred on the origin (8000 mm3): the body the modify, transform and construct dialogs of T-39
/// work on (`--demo parts`).
fn parts() -> DemoResult<(Arc<Model>, Engine)> {
  let mut builder = Document::builder();
  let (sketch, profile) = rectangle_step(&mut builder, (-20.0, -10.0), (40.0, 20.0), "Block sketch")?;
  let extruded = extrude(sketch, profile, "10 mm", Operation::NewBody)?;
  let step = builder
    .step(Some("Block extrude".into()), extruded)
    .context("extrude")?;
  builder
    .body(Some("Block".into()), BodyKind::Solid { created_by: step })
    .context("body")?;
  let engine = Engine::new();
  let model = rebuild(&engine, &builder.snapshot().context("document")?);
  built(&model)?;
  Ok((model, engine))
}

/// One sketch with a closed 40 x 20 mm rectangle and a parameter `height` (5 mm), no body yet: the starting point of the
/// Extrude dialog (`--demo sketch`).
fn sketch() -> DemoResult<(Arc<Model>, Engine)> {
  let mut builder = Document::builder();
  builder.parameter(parameter("height", "5 mm"));
  rectangle_step(&mut builder, (-20.0, -10.0), (40.0, 20.0), "Profile sketch")?;
  let engine = Engine::new();
  let model = rebuild(&engine, &builder.snapshot().context("document")?);
  built(&model)?;
  Ok((model, engine))
}

/// A circle sketch of radius `radius` about the origin of `plane`.
fn circle_step(builder: &mut DocumentBuilder, plane: PlaneRef, radius: f64, name: &str) -> DemoResult<StepId> {
  let mut sketch = Sketch::new();
  let centre = sketch.add_point(0.0, 0.0).context("point")?;
  sketch.add_circle(centre, radius).context("circle")?;
  sketch
    .add_constraint(Position::Fix {
      point: centre,
      x: 0.0,
      y: 0.0,
    })
    .context("fix")?;
  let step = StepKind::Sketch(SketchStep {
    plane,
    sketch: sketch.to_data(),
    bindings: Vec::new(),
    projected_edges: Vec::new(),
  });
  builder.step(Some(name.into()), step).context("circle sketch")
}

/// A line from (0, 0) to (0, `length`) in the sketch plane (the sweep path of the `solids` demo).
fn line_step(builder: &mut DocumentBuilder, plane: PlaneRef, length: f64, name: &str) -> DemoResult<StepId> {
  let mut sketch = Sketch::new();
  let a = sketch.add_point(0.0, 0.0).context("point")?;
  let b = sketch.add_point(0.0, length).context("point")?;
  sketch.add_line(a, b).context("line")?;
  let step = StepKind::Sketch(SketchStep {
    plane,
    sketch: sketch.to_data(),
    bindings: Vec::new(),
    projected_edges: Vec::new(),
  });
  builder.step(Some(name.into()), step).context("line sketch")
}

/// The sketches the solid feature dialogs work on, no body yet (`--demo solids`): a 40 x 20 base rectangle, a 10 x 10
/// ring profile to revolve about the Y axis, a circle (radius 5) and a vertical 40 mm line on XZ to sweep, a plane 30 mm
/// above XY with a 10 x 10 rectangle on it to loft to the base.
fn solids() -> DemoResult<(Arc<Model>, Engine)> {
  let mut builder = Document::builder();
  builder.parameter(parameter("height", "5 mm"));
  let xy = PlaneRef::Origin { plane: OriginPlane::Xy };
  rectangle_step(&mut builder, (-20.0, -10.0), (40.0, 20.0), "Base sketch")?;
  rectangle_step(&mut builder, (30.0, 0.0), (10.0, 10.0), "Ring sketch")?;
  circle_step(&mut builder, xy.clone(), 5.0, "Circle sketch")?;
  let xz = PlaneRef::Origin { plane: OriginPlane::Xz };
  line_step(&mut builder, xz, 40.0, "Path sketch")?;
  let plane = StepKind::ConstructionPlane(ConstructionPlaneStep {
    definition: PlaneDefinition::Offset {
      base: xy,
      distance: expr("30 mm")?,
    },
  });
  let top = builder.step(Some("Top plane".into()), plane).context("plane")?;
  let top_rect = StepKind::Sketch(SketchStep {
    plane: PlaneRef::Construction { step: top },
    sketch: rectangle(-5.0, -5.0, 10.0, 10.0)?.to_data(),
    bindings: Vec::new(),
    projected_edges: Vec::new(),
  });
  builder
    .step(Some("Top sketch".into()), top_rect)
    .context("top sketch")?;
  let engine = Engine::new();
  let model = rebuild(&engine, &builder.snapshot().context("document")?);
  built(&model)?;
  Ok((model, engine))
}

/// Builds and rebuilds the named demo document with the engine that built it (takes a moment; call it off the UI
/// thread).
pub fn build_demo_with_engine(name: &str) -> DemoResult<(Arc<Model>, Engine)> {
  match name {
    "bracket" => bracket(),
    "block" => block(),
    "heavy" => super::demo_heavy::heavy(),
    "sketch" => sketch(),
    "solids" => solids(),
    "parts" => parts(),
    other => Err(format!("unknown demo '{other}' (available: {})", DEMOS.join(", "))),
  }
}

/// The model of a demo, without its engine.
#[cfg(test)]
pub fn build_demo(name: &str) -> DemoResult<Arc<Model>> {
  build_demo_with_engine(name).map(|(model, _)| model)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_bracket_builds_with_two_bodies() {
    let model = build_demo("bracket").unwrap();
    assert_eq!(model.bodies().len(), 2);
    assert!(model.is_complete());
  }

  #[test]
  fn an_unknown_demo_is_refused_with_the_list() {
    let error = build_demo("nope").unwrap_err();
    assert!(error.contains("bracket"), "{error}");
  }
}
