//! T-37: edges of bodies projected into a sketch (AC-3.7): they become curves of the rebuilt sketch, follow the body,
//! and fail the step with a message when the edge is gone.

use std::f64::consts::PI;

use daidalos_kernel::Kernel;
use daidalos_sketch::{ProjectedCurve, Sketch};

use super::rebuild_support::*;
use crate::document::{
  BodyKind, Document, EdgeRef, GeometryHint, GeometryKind, Operation, OriginPlane, PlaneRef, SketchStep, StepId,
  StepKind,
};
use crate::rebuild::{Engine, Model, StepStatus};

/// References to the edges of a body whose centre lies at height `z`.
fn edges_at(model: &Model, plate: &Plate, z: f64) -> Vec<EdgeRef> {
  edges_of_step(model, plate, plate.extrude, z)
}

/// Like `edges_at`, with references to the result of `step`.
fn edges_of_step(model: &Model, plate: &Plate, step: StepId, z: f64) -> Vec<EdgeRef> {
  let kernel = Kernel::lock();
  let shape = model.body(plate.body).unwrap();
  let infos = kernel.edge_infos(shape).unwrap();
  let topology = crate::naming::BodyTopology::new(&kernel, shape);
  (0..infos.len())
    .filter(|&index| (infos[index].centroid[2] - z).abs() < 1e-6)
    .map(|index| topology.edge_ref(step, Some(plate.body), index).unwrap())
    .collect()
}

fn projecting_sketch(document: &mut Document, plane: PlaneRef, edges: Vec<EdgeRef>) -> StepId {
  let kind = StepKind::Sketch(SketchStep {
    plane,
    sketch: Sketch::new().to_data(),
    bindings: Vec::new(),
    projected_edges: edges,
  });
  document.add_step(None, kind).unwrap()
}

/// The plate with a second sketch on its top face that projects the four top edges.
fn plate_with_projection() -> (Plate, StepId) {
  let mut plate = plate();
  let first = rebuild(&Engine::new(), &plate.document);
  let top = top_face(&first, plate.body, plate.extrude);
  let edges = edges_at(&first, &plate, 10.0);
  assert_eq!(edges.len(), 4);
  let step = projecting_sketch(&mut plate.document, PlaneRef::Face { face: top }, edges);
  (plate, step)
}

fn profile_areas(model: &Model, step: StepId) -> Vec<f64> {
  let output = model.sketch_output(step).expect("the sketch was built");
  output.profiles.iter().map(|profile| profile.area).collect()
}

#[test]
fn the_top_edges_of_a_plate_become_lines_and_one_profile() {
  let (plate, step) = plate_with_projection();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let output = model.sketch_output(step).unwrap();
  assert_eq!(output.projections.len(), 4);
  assert!(
    output
      .projections
      .iter()
      .all(|projection| matches!(projection.curves[..], [ProjectedCurve::Line { .. }]))
  );
  let areas = profile_areas(&model, step);
  assert_eq!(areas.len(), 1);
  assert!((areas[0] - 800.0).abs() < 1e-6, "{areas:?}");
}

#[test]
fn a_profile_of_projected_edges_can_be_extruded() {
  let (mut plate, step) = plate_with_projection();
  let model = rebuild(&Engine::new(), &plate.document);
  let profile = model.sketch_output(step).unwrap().profiles[0].id.value();
  let extrude_step = plate
    .document
    .add_step(None, extrude(step, profile, "5 mm", Operation::NewBody))
    .unwrap();
  let body = plate
    .document
    .add_body(
      None,
      BodyKind::Solid {
        created_by: extrude_step,
      },
    )
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(model.is_complete(), "{:?}", model.reports());
  assert!((volume(&model, body) - 800.0 * 5.0).abs() < 1e-6 * 4000.0);
}

#[test]
fn the_projection_follows_the_body_when_a_parameter_changes() {
  let (mut plate, step) = plate_with_projection();
  set(&mut plate.document, "width", "60 mm");
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let areas = profile_areas(&model, step);
  assert!((areas[0] - 1200.0).abs() < 1e-6, "{areas:?}");
  set(&mut plate.document, "height", "25 mm");
  let model = rebuild(&Engine::new(), &plate.document);
  assert!((profile_areas(&model, step)[0] - 1500.0).abs() < 1e-6);
}

#[test]
fn an_edge_that_is_gone_fails_the_step_with_the_reason() {
  let (mut plate, step) = plate_with_projection();
  if let Some(StepKind::Sketch(sketch)) = plate.document.step(step).map(|found| found.kind.clone()) {
    let mut gone = sketch;
    gone.projected_edges[1].hint = Some(GeometryHint {
      centroid: [500.0, 500.0, 500.0],
      measure: 999.0,
      normal: None,
      kind: Some(GeometryKind::Line),
    });
    gone.projected_edges[1].key = "e999".into();
    plate
      .document
      .edit_step(step, |found| found.kind = StepKind::Sketch(gone))
      .unwrap();
  }
  let model = rebuild(&Engine::new(), &plate.document);
  let StepStatus::Failed(message) = &model.report(step).unwrap().status else {
    panic!("expected a failure: {:?}", model.report(step));
  };
  assert!(message.contains("projected edge 2"), "{message}");
}

#[test]
fn a_circular_edge_becomes_a_circle_and_a_side_view_a_line() {
  let mut document = Document::new();
  let mut sketch = Sketch::new();
  let center = sketch.add_point(0.0, 0.0).unwrap();
  sketch.add_circle(center, 5.0).unwrap();
  let profile = only_profile(&sketch);
  let first = document
    .add_step(
      None,
      StepKind::Sketch(SketchStep {
        plane: PlaneRef::Origin { plane: OriginPlane::Xy },
        sketch: sketch.to_data(),
        bindings: Vec::new(),
        projected_edges: Vec::new(),
      }),
    )
    .unwrap();
  let extrude_step = document
    .add_step(None, extrude(first, profile, "10 mm", Operation::NewBody))
    .unwrap();
  let body = document
    .add_body(
      None,
      BodyKind::Solid {
        created_by: extrude_step,
      },
    )
    .unwrap();
  let base = rebuild(&Engine::new(), &document);
  let holder = Plate {
    document: Document::new(),
    sketch: first,
    extrude: extrude_step,
    body,
    profile,
  };
  let top = edges_at(&base, &holder, 10.0);
  assert_eq!(top.len(), 1, "the top circle");
  let flat = projecting_sketch(&mut document, PlaneRef::Origin { plane: OriginPlane::Xy }, top.clone());
  let side = projecting_sketch(&mut document, PlaneRef::Origin { plane: OriginPlane::Xz }, top);
  let model = rebuild(&Engine::new(), &document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let [ProjectedCurve::Circle { center, radius }] = model.sketch_output(flat).unwrap().projections[0].curves[..] else {
    panic!("{:?}", model.sketch_output(flat).unwrap().projections);
  };
  assert!(center.0.abs() < 1e-9 && center.1.abs() < 1e-9 && (radius - 5.0).abs() < 1e-9);
  let areas = profile_areas(&model, flat);
  assert!((areas[0] - PI * 25.0).abs() < 1e-6);
  let curves = &model.sketch_output(side).unwrap().projections[0].curves;
  assert_eq!(curves.len(), 1, "a circle seen edge on is one line: {curves:?}");
  let width = curves
    .iter()
    .filter_map(|curve| match curve {
      ProjectedCurve::Line { a, b } => Some([a.0, b.0]),
      _ => None,
    })
    .flatten()
    .fold((f64::MAX, f64::MIN), |(low, high), x| (low.min(x), high.max(x)));
  assert!(
    (width.0 + 5.0).abs() < 1e-3 && (width.1 - 5.0).abs() < 1e-3,
    "{width:?}"
  );
}

#[test]
fn the_rounded_corners_of_a_filleted_plate_project_as_arcs() {
  let mut plate = plate();
  let base = rebuild(&Engine::new(), &plate.document);
  let corners = vertical_edges(&base, plate.body, plate.extrude);
  let fillet = plate
    .document
    .add_step(None, fillet_step(plate.body, corners, "3 mm"))
    .unwrap();
  let rounded = rebuild(&Engine::new(), &plate.document);
  assert!(rounded.is_complete(), "{:?}", rounded.reports());
  let top = top_face(&rounded, plate.body, fillet);
  let edges = edges_of_step(&rounded, &plate, fillet, 10.0);
  assert_eq!(edges.len(), 8, "four sides and four arcs");
  let step = projecting_sketch(&mut plate.document, PlaneRef::Face { face: top }, edges);
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let output = model.sketch_output(step).unwrap();
  let arcs = output
    .projections
    .iter()
    .filter(
      |projection| matches!(projection.curves[..], [ProjectedCurve::Arc { radius, .. }] if (radius - 3.0).abs() < 1e-6),
    )
    .count();
  assert_eq!(arcs, 4);
  let areas = profile_areas(&model, step);
  assert_eq!(areas.len(), 1);
  assert!((areas[0] - (800.0 - (4.0 - PI) * 9.0)).abs() < 1e-3, "{areas:?}");
}

#[test]
fn a_reference_for_a_sketch_points_at_the_step_before_it() {
  let (plate, step) = plate_with_projection();
  let model = rebuild(&Engine::new(), &plate.document);
  assert_eq!(model.step_before(step), Some(plate.extrude));
  assert_eq!(
    model.step_before(plate.sketch),
    None,
    "the first step has nothing before it"
  );
  assert_eq!(model.step_before(plate.extrude), Some(plate.sketch));
}
