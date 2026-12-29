//! AC-10.2: an imported STEP body is used by the solid features like a native body. A 40 x 20 x 10 mm box is imported
//! from a STEP file; on that body a fillet, a shell, a hole, a join and a cut with a native body, a sketch on one of
//! its faces with an extrude from it, and a projection of its face edges are applied. Every case checks the analytic
//! volume (or area) after the rebuild and again after the project was saved and loaded.

use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use daidalos_kernel::{Kernel, ensure_test_worker};
use daidalos_model::document::{
  BodyId, BodyKind, BooleanOp, CombineStep, DimensionBinding, Document, EdgeDressUp, EdgeRef, Expression, Extent,
  ExtrudeStep, FaceRef, HoleDepth, HoleKind, HoleStep, Operation, OriginPlane, PlaneRef, ProfileRef, ShellStep,
  SketchStep, StepId, StepKind,
};
use daidalos_model::naming::BodyTopology;
use daidalos_model::rebuild::{Engine, Model};
use daidalos_sketch::{Dimension, Orientation, Position, ProfileOptions, Sketch};

use crate::project::{Assets, Project, read_project_bytes, write_project_bytes};

const LENGTH: f64 = 40.0;
const WIDTH: f64 = 20.0;
const HEIGHT: f64 = 10.0;
const BOX: f64 = LENGTH * WIDTH * HEIGHT;

/// The imported box: the document, the import step, the body and the assets that hold the STEP file.
struct Imported {
  document: Document,
  step: StepId,
  body: BodyId,
  assets: Assets,
}

fn imported() -> Imported {
  ensure_test_worker().unwrap();
  let bytes = {
    let kernel = Kernel::lock();
    let shape = kernel.make_box(LENGTH, WIDTH, HEIGHT).unwrap();
    kernel.write_step_bytes(&[&shape]).unwrap()
  };
  let mut document = Document::new();
  let (step, body) = document.import_step_body("Box", "box.step".into()).unwrap();
  let mut assets = Assets::new();
  assets.insert("box.step", bytes);
  Imported {
    document,
    step,
    body,
    assets,
  }
}

fn expr(text: &str) -> Expression {
  Expression::new(text).unwrap()
}

fn rebuild(assets: &Assets, document: &Document) -> Arc<Model> {
  let engine = Engine::with_assets(Arc::new(assets.clone()));
  engine.rebuild_blocking(Arc::new(document.clone()), &AtomicBool::new(false), &mut |_| {})
}

fn volume(model: &Model, body: BodyId) -> f64 {
  Kernel::lock()
    .volume(model.body(body).expect("the body exists"))
    .unwrap()
}

fn close(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() < 1e-6 * expected.abs().max(1.0),
    "{actual} != {expected}"
  );
}

/// The faces and edges of the imported box as references (named by the import step).
fn face_where(imported: &Imported, keep: impl Fn(&daidalos_model::document::GeometryHint) -> bool) -> Vec<FaceRef> {
  let model = rebuild(&imported.assets, &imported.document);
  let kernel = Kernel::lock();
  let topology = BodyTopology::new(&kernel, model.body(imported.body).unwrap());
  let hints = topology.faces().unwrap().to_vec();
  (0..hints.len())
    .filter(|&index| keep(&hints[index]))
    .map(|index| topology.face_ref(imported.step, Some(imported.body), index).unwrap())
    .collect()
}

fn edges_where(imported: &Imported, keep: impl Fn(&daidalos_model::document::GeometryHint) -> bool) -> Vec<EdgeRef> {
  let model = rebuild(&imported.assets, &imported.document);
  let kernel = Kernel::lock();
  let topology = BodyTopology::new(&kernel, model.body(imported.body).unwrap());
  let hints = topology.edges().unwrap().to_vec();
  (0..hints.len())
    .filter(|&index| keep(&hints[index]))
    .map(|index| topology.edge_ref(imported.step, Some(imported.body), index).unwrap())
    .collect()
}

fn top(imported: &Imported) -> FaceRef {
  let faces = face_where(imported, |face| face.normal.is_some_and(|normal| normal[2] > 0.999));
  assert_eq!(faces.len(), 1);
  faces.into_iter().next().unwrap()
}

fn top_edges(imported: &Imported) -> Vec<EdgeRef> {
  let edges = edges_where(imported, |edge| (edge.centroid[2] - HEIGHT).abs() < 1e-6);
  assert_eq!(edges.len(), 4);
  edges
}

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Sketch {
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
  for (line, value) in [(lines[0], width), (lines[1], height)] {
    sketch.add_constraint(Dimension::Length { line, value }).unwrap();
  }
  sketch
}

/// A sketch step with one rectangle on `plane`; returns the step and the profile id.
fn add_rectangle(document: &mut Document, plane: PlaneRef, at: (f64, f64), size: (f64, f64)) -> (StepId, u64) {
  let sketch = rectangle(at.0, at.1, size.0, size.1);
  let profiles = sketch.profiles(&ProfileOptions::default()).unwrap();
  assert_eq!(profiles.len(), 1);
  let profile = profiles[0].id.value();
  let step = document
    .add_step(
      None,
      StepKind::Sketch(SketchStep {
        plane,
        sketch: sketch.to_data(),
        bindings: Vec::<DimensionBinding>::new(),
        projected_edges: Vec::new(),
      }),
    )
    .unwrap();
  (step, profile)
}

fn extrude(sketch: StepId, profile: u64, distance: &str, operation: Operation) -> StepKind {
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

/// A native box on the XY plane from (x, y) of size w x h and 10 mm high, as a new body.
fn native_box(document: &mut Document, at: (f64, f64), size: (f64, f64)) -> BodyId {
  let (sketch, profile) = add_rectangle(document, PlaneRef::Origin { plane: OriginPlane::Xy }, at, size);
  let step = document
    .add_step(None, extrude(sketch, profile, "10 mm", Operation::NewBody))
    .unwrap();
  document.add_body(None, BodyKind::Solid { created_by: step }).unwrap()
}

/// Rebuilds, expects no error, and returns the model; then saves the project, loads it and expects the same volume of
/// `body` (the closing check of every case).
fn built_and_reloaded(document: &Document, assets: &Assets, body: BodyId) -> f64 {
  let model = rebuild(assets, document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let found = volume(&model, body);
  let bytes = write_project_bytes(&Project {
    assets: assets.clone(),
    ..Project::new(document.clone())
  })
  .unwrap();
  let loaded = read_project_bytes(&bytes).unwrap();
  assert_eq!(&loaded.document, document);
  let again = rebuild(&loaded.assets, &loaded.document);
  assert!(again.is_complete(), "{:?}", again.reports());
  close(volume(&again, body), found);
  found
}

#[test]
fn a_fillet_of_an_edge_of_an_imported_body_removes_the_corner_of_the_round() {
  let mut part = imported();
  let edge = edges_where(&part, |edge| {
    (edge.centroid[2] - HEIGHT).abs() < 1e-6 && (edge.centroid[1]).abs() < 1e-6
  });
  assert_eq!(edge.len(), 1);
  part
    .document
    .add_step(
      None,
      StepKind::Fillet(EdgeDressUp {
        body: part.body,
        edges: edge,
        size: expr("2 mm"),
      }),
    )
    .unwrap();
  let found = built_and_reloaded(&part.document, &part.assets, part.body);
  close(found, BOX - (1.0 - PI / 4.0) * 4.0 * LENGTH);
}

#[test]
fn a_shell_of_an_imported_body_with_an_open_face_leaves_the_walls() {
  let mut part = imported();
  let open = top(&part);
  part
    .document
    .add_step(
      None,
      StepKind::Shell(ShellStep {
        body: part.body,
        open_faces: vec![open],
        thickness: expr("2 mm"),
      }),
    )
    .unwrap();
  let found = built_and_reloaded(&part.document, &part.assets, part.body);
  close(found, BOX - (LENGTH - 4.0) * (WIDTH - 4.0) * (HEIGHT - 2.0));
}

#[test]
fn a_hole_in_a_face_of_an_imported_body_takes_a_cylinder_away() {
  let mut part = imported();
  let face = top(&part);
  part
    .document
    .add_step(
      None,
      StepKind::Hole(HoleStep {
        body: part.body,
        face,
        // Centres are in the frame of the face, whose origin is the centre of the face (10 mm in y is on its edge).
        centers: vec![[expr("5 mm"), expr("5 mm")]],
        diameter: expr("6 mm"),
        head: HoleKind::Simple,
        depth: HoleDepth::Through,
      }),
    )
    .unwrap();
  let found = built_and_reloaded(&part.document, &part.assets, part.body);
  close(found, BOX - PI * 9.0 * HEIGHT);
}

fn combine(part: &mut Imported, tool: BodyId, operation: BooleanOp) {
  part
    .document
    .add_step(
      None,
      StepKind::Combine(CombineStep {
        target: part.body,
        tools: vec![tool],
        operation,
        keep_tools: false,
      }),
    )
    .unwrap();
}

/// A native box 20 x 10 x 10 mm that overlaps the imported one by 10 x 10 x 10 mm.
fn overlapping_tool(part: &mut Imported) -> BodyId {
  native_box(&mut part.document, (30.0, 5.0), (20.0, 10.0))
}

#[test]
fn a_native_body_is_joined_to_an_imported_body() {
  let mut part = imported();
  let tool = overlapping_tool(&mut part);
  combine(&mut part, tool, BooleanOp::Join);
  let found = built_and_reloaded(&part.document, &part.assets, part.body);
  close(found, BOX + 2000.0 - 1000.0);
}

#[test]
fn a_native_body_is_cut_out_of_an_imported_body() {
  let mut part = imported();
  let tool = overlapping_tool(&mut part);
  combine(&mut part, tool, BooleanOp::Cut);
  let found = built_and_reloaded(&part.document, &part.assets, part.body);
  close(found, BOX - 1000.0);
}

#[test]
fn a_sketch_on_a_face_of_an_imported_body_extrudes_onto_it() {
  let mut part = imported();
  let face = top(&part);
  let (sketch, profile) = add_rectangle(&mut part.document, PlaneRef::Face { face }, (2.0, 2.0), (6.0, 6.0));
  part
    .document
    .add_step(
      None,
      extrude(sketch, profile, "5 mm", Operation::Join { target: part.body }),
    )
    .unwrap();
  let found = built_and_reloaded(&part.document, &part.assets, part.body);
  close(found, BOX + 36.0 * 5.0);
}

#[test]
fn the_edges_of_a_face_of_an_imported_body_are_projected_into_a_sketch() {
  let mut part = imported();
  let face = top(&part);
  let edges = top_edges(&part);
  let step = part
    .document
    .add_step(
      None,
      StepKind::Sketch(SketchStep {
        plane: PlaneRef::Face { face },
        sketch: Sketch::new().to_data(),
        bindings: Vec::new(),
        projected_edges: edges,
      }),
    )
    .unwrap();
  let model = rebuild(&part.assets, &part.document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let profiles = &model.sketch_output(step).expect("the sketch was built").profiles;
  assert_eq!(profiles.len(), 1);
  close(profiles[0].area, LENGTH * WIDTH);
  // After saving and loading the projection resolves again.
  let bytes = write_project_bytes(&Project {
    assets: part.assets.clone(),
    ..Project::new(part.document.clone())
  })
  .unwrap();
  let loaded = read_project_bytes(&bytes).unwrap();
  let again = rebuild(&loaded.assets, &loaded.document);
  assert!(again.is_complete(), "{:?}", again.reports());
  close(again.sketch_output(step).unwrap().profiles[0].area, LENGTH * WIDTH);
}
