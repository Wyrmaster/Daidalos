//! FR-25: Scale about a fixed point (origin, body centre, face centre, point) and per axis, against the real kernel.

use std::f64::consts::PI;

use daidalos_kernel::Kernel;

use super::rebuild_support::*;
use crate::document::{
  AxisRef, BodyId, BodyKind, Document, MoveStep, Operation, OriginAxis, ProfileRef, RevolveStep, ScaleCentre,
  ScaleStep, StepId, StepKind,
};
use crate::rebuild::{Engine, Model, StepStatus};

fn scale_kind(bodies: Vec<BodyId>, factor: &str, centre: ScaleCentre, factors: Option<[&str; 3]>) -> StepKind {
  StepKind::Scale(ScaleStep {
    bodies,
    factor: expr(factor),
    centre,
    factors: factors.map(|values| values.map(expr)),
  })
}

fn bounds(model: &Model, body: BodyId) -> ([f64; 3], [f64; 3]) {
  let kernel = Kernel::lock();
  let bounds = kernel.bounding_box(model.body(body).unwrap()).unwrap();
  (bounds.min, bounds.max)
}

fn assert_near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0),
    "{actual} != {expected}"
  );
}

fn near(actual: [f64; 3], expected: [f64; 3]) {
  for axis in 0..3 {
    assert!(
      (actual[axis] - expected[axis]).abs() < 1e-6,
      "{actual:?} != {expected:?}"
    );
  }
}

fn built(document: &Document) -> std::sync::Arc<Model> {
  let model = rebuild(&Engine::new(), document);
  assert!(model.is_complete(), "{:?}", model.reports());
  model
}

fn scaled_plate(centre: impl FnOnce(&super::rebuild_support::Plate) -> ScaleCentre) -> (std::sync::Arc<Model>, BodyId) {
  let mut plate = plate();
  let centre = centre(&plate);
  let kind = scale_kind(vec![plate.body], "2", centre, None);
  plate.document.add_step(None, kind).unwrap();
  (built(&plate.document), plate.body)
}

#[test]
fn body_centre_keeps_the_centre_of_the_bounding_box() {
  let (model, body) = scaled_plate(|_| ScaleCentre::BodyCentre);
  let (min, max) = bounds(&model, body);
  near(min, [-20.0, -10.0, -5.0]);
  near(max, [60.0, 30.0, 15.0]);
  assert_near(volume(&model, body), 8.0 * 8000.0);
}

#[test]
fn origin_scales_about_the_coordinate_origin() {
  let (model, body) = scaled_plate(|_| ScaleCentre::Origin);
  let (min, max) = bounds(&model, body);
  near(min, [0.0; 3]);
  near(max, [80.0, 40.0, 20.0]);
}

#[test]
fn a_point_stays_where_it_is() {
  let point = [expr("40 mm"), expr("0 mm"), expr("10 mm")];
  let (model, body) = scaled_plate(|_| ScaleCentre::Point { point });
  let (min, max) = bounds(&model, body);
  near(min, [-40.0, 0.0, -10.0]);
  near(max, [40.0, 40.0, 10.0]);
}

#[test]
fn the_centre_of_a_face_stays_where_it_is() {
  let (model, body) = scaled_plate(|plate| {
    let model = rebuild(&Engine::new(), &plate.document);
    ScaleCentre::Face {
      face: top_face(&model, plate.body, plate.extrude),
    }
  });
  let (min, max) = bounds(&model, body);
  near(min, [-20.0, -10.0, -10.0]);
  near(max, [60.0, 30.0, 10.0]);
}

#[test]
fn several_bodies_scale_about_their_common_centre() {
  let mut plate = plate();
  let body = plate.body;
  let document = &mut plate.document;
  let moved = document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![body],
        translation: [expr("100 mm"), expr("0"), expr("0")],
        rotation: None,
        copy: true,
      }),
    )
    .unwrap();
  let copy = document.add_body(None, BodyKind::Solid { created_by: moved }).unwrap();
  document
    .add_step(None, scale_kind(vec![body, copy], "2", ScaleCentre::BodyCentre, None))
    .unwrap();
  let model = built(document);
  // together the bodies span x 0..140 (centre 70, y 10, z 5): the distance of the centres doubles
  let (first_min, first_max) = bounds(&model, body);
  let (second_min, second_max) = bounds(&model, copy);
  near(first_min, [-70.0, -10.0, -5.0]);
  near(first_max, [10.0, 30.0, 15.0]);
  near(second_min, [130.0, -10.0, -5.0]);
  near(second_max, [210.0, 30.0, 15.0]);
}

#[test]
fn each_axis_has_its_own_factor() {
  let mut plate = plate();
  let kind = scale_kind(vec![plate.body], "1", ScaleCentre::BodyCentre, Some(["2", "1", "0.5"]));
  plate.document.add_step(None, kind).unwrap();
  let model = built(&plate.document);
  let (min, max) = bounds(&model, plate.body);
  near(min, [-20.0, 0.0, 2.5]);
  near(max, [60.0, 20.0, 7.5]);
  assert_near(volume(&model, plate.body), 8000.0);
}

#[test]
fn a_cylinder_becomes_an_elliptic_one_and_stays_valid() {
  let mut plate = plate();
  let revolve = plate
    .document
    .add_step(
      None,
      StepKind::Revolve(RevolveStep {
        profiles: vec![ProfileRef {
          sketch: plate.sketch,
          profile: plate.profile,
        }],
        axis: AxisRef::Origin { axis: OriginAxis::X },
        angle: expr("360 deg"),
        operation: Operation::NewBody,
      }),
    )
    .unwrap();
  let body = plate
    .document
    .add_body(None, BodyKind::Solid { created_by: revolve })
    .unwrap();
  let before = volume(&built(&plate.document), body);
  let kind = scale_kind(vec![body], "1", ScaleCentre::BodyCentre, Some(["1", "2", "1"]));
  plate.document.add_step(None, kind).unwrap();
  let model = built(&plate.document);
  let after = volume(&model, body);
  assert!((after / before - 2.0).abs() < 0.02, "{before} -> {after} ({PI})");
}

#[test]
fn a_factor_of_zero_is_a_step_error() {
  let mut plate = plate();
  let kind = scale_kind(vec![plate.body], "1", ScaleCentre::BodyCentre, Some(["1", "0", "1"]));
  let step: StepId = plate.document.add_step(None, kind).unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  match &model.report(step).unwrap().status {
    StepStatus::Failed(message) => assert!(message.contains("between 0.001 and 1000"), "{message}"),
    other => panic!("expected a failure, got {other:?}"),
  }
}

#[test]
fn a_factor_outside_the_range_of_the_dialog_is_a_step_error() {
  for (factor, factors) in [("2000", None), ("0.0001", None), ("1", Some(["1", "1", "5000"]))] {
    let mut plate = plate();
    let kind = scale_kind(vec![plate.body], factor, ScaleCentre::BodyCentre, factors);
    let step: StepId = plate.document.add_step(None, kind).unwrap();
    let model = rebuild(&Engine::new(), &plate.document);
    match &model.report(step).unwrap().status {
      StepStatus::Failed(message) => assert!(message.contains("between 0.001 and 1000"), "{message}"),
      other => panic!("expected a failure, got {other:?}"),
    }
  }
}

#[test]
fn a_step_from_before_loads_as_a_uniform_scale_about_the_origin() {
  let old = r#"{"bodies":[1],"factor":"2"}"#;
  let step: ScaleStep = serde_json::from_str(old).unwrap();
  assert_eq!(step.centre, ScaleCentre::Origin);
  assert_eq!(step.factors, None);
  assert_eq!(
    serde_json::to_string(&step).unwrap(),
    old.replace("[1]", &serde_json::to_string(&step.bodies).unwrap())
  );
}

#[test]
fn centre_and_factors_survive_a_round_trip() {
  let step = ScaleStep {
    bodies: vec![BodyId(1)],
    factor: expr("1"),
    centre: ScaleCentre::Point {
      point: [expr("1 mm"), expr("2 mm"), expr("3 mm")],
    },
    factors: Some(["2", "1", "3"].map(expr)),
  };
  let text = serde_json::to_string(&step).unwrap();
  assert_eq!(serde_json::from_str::<ScaleStep>(&text).unwrap(), step);
  let body_centre = ScaleStep {
    centre: ScaleCentre::BodyCentre,
    factors: None,
    ..step
  };
  let text = serde_json::to_string(&body_centre).unwrap();
  assert!(text.contains("body_centre") && !text.contains("factors"));
  assert_eq!(serde_json::from_str::<ScaleStep>(&text).unwrap(), body_centre);
}
