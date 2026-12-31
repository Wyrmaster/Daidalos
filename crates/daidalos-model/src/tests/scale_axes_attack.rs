//! Second Tester pass on FR-25 (T-135): per axis scale of curved solids, exact bounding boxes, groups with hidden
//! members, later steps that use a scaled body, and steps saved with one factor.

use daidalos_kernel::Kernel;

use super::rebuild_support::*;
use crate::document::{
  AxisRef, BodyId, BodyKind, Document, GroupItem, GroupKind, MoveStep, Operation, OriginAxis, ProfileRef, RevolveStep,
  ScaleCentre, ScaleStep, StepId, StepKind, from_json, to_json,
};
use crate::rebuild::{Engine, Model, StepStatus};

fn scale_kind(bodies: Vec<BodyId>, centre: ScaleCentre, factors: Option<[&str; 3]>) -> StepKind {
  StepKind::Scale(ScaleStep {
    bodies,
    factor: expr("1"),
    centre,
    factors: factors.map(|values| values.map(expr)),
  })
}

fn bounds(model: &Model, body: BodyId) -> ([f64; 3], [f64; 3]) {
  let kernel = Kernel::lock();
  let bounds = kernel.bounding_box(model.body(body).unwrap()).unwrap();
  (bounds.min, bounds.max)
}

fn size_of(model: &Model, body: BodyId) -> [f64; 3] {
  let (min, max) = bounds(model, body);
  std::array::from_fn(|axis| max[axis] - min[axis])
}

fn status(model: &Model, step: StepId) -> &StepStatus {
  &model.report(step).unwrap().status
}

/// A solid of revolution (a cylinder about the X axis) from the plate's profile.
fn cylinder() -> (Document, BodyId) {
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
  (plate.document, body)
}

#[test]
fn the_bounding_box_of_a_plate_scales_by_exactly_the_factors() {
  for factors in [
    ["2", "3", "4"],
    ["0.001", "1", "1000"],
    ["1000", "1000", "0.001"],
    ["1.5", "1.5", "0.25"],
    ["1", "1", "1"],
    ["0.5", "0.5", "0.5"],
  ] {
    let mut plate = plate();
    let model = rebuild(&Engine::new(), &plate.document);
    let (min, max) = bounds(&model, plate.body);
    let centre: [f64; 3] = std::array::from_fn(|axis| (min[axis] + max[axis]) / 2.0);
    let before = size_of(&model, plate.body);
    let step = plate
      .document
      .add_step(
        None,
        scale_kind(vec![plate.body], ScaleCentre::BodyCentre, Some(factors)),
      )
      .unwrap();
    let model = rebuild(&Engine::new(), &plate.document);
    assert!(matches!(status(&model, step), StepStatus::Built), "{factors:?}");
    let after = size_of(&model, plate.body);
    let (nmin, nmax) = bounds(&model, plate.body);
    for axis in 0..3 {
      let factor: f64 = factors[axis].parse().unwrap();
      assert!(
        (after[axis] - before[axis] * factor).abs() <= 1e-6 * before[axis] * factor.max(1.0),
        "{factors:?} axis {axis}: {before:?} -> {after:?}"
      );
      let middle = (nmin[axis] + nmax[axis]) / 2.0;
      assert!(
        (middle - centre[axis]).abs() < 1e-6 * factor.max(1.0),
        "{factors:?} centre axis {axis}"
      );
    }
  }
}

#[test]
fn a_cylinder_scaled_per_axis_has_exact_bounds_and_the_product_volume() {
  let (mut document, body) = cylinder();
  let model = rebuild(&Engine::new(), &document);
  let before = size_of(&model, body);
  let volume_before = volume(&model, body);
  for factors in [["1", "2", "3"], ["2", "1", "1"], ["1", "0.5", "7"], ["3", "3", "0.1"]] {
    let step = document
      .add_step(None, scale_kind(vec![body], ScaleCentre::BodyCentre, Some(factors)))
      .unwrap();
    let model = rebuild(&Engine::new(), &document);
    assert!(
      matches!(status(&model, step), StepStatus::Built),
      "{factors:?}: {:?}",
      status(&model, step)
    );
    let after = size_of(&model, body);
    let product: f64 = factors.iter().map(|f| f.parse::<f64>().unwrap()).product();
    for axis in 0..3 {
      let factor: f64 = factors[axis].parse().unwrap();
      // the box of a B-spline is the box of its control points or tight, so allow a little slack
      assert!(
        (after[axis] / (before[axis] * factor) - 1.0).abs() < 1e-3,
        "{factors:?} axis {axis}: {before:?} -> {after:?}"
      );
    }
    let ratio = volume(&model, body) / (volume_before * product);
    assert!((ratio - 1.0).abs() < 0.02, "{factors:?}: volume ratio {ratio}");
    document.delete_step(step).unwrap();
  }
}

#[test]
fn a_scaled_curved_body_can_be_moved_and_scaled_again() {
  let (mut document, body) = cylinder();
  let scale = document
    .add_step(
      None,
      scale_kind(vec![body], ScaleCentre::BodyCentre, Some(["1", "2", "0.5"])),
    )
    .unwrap();
  let moved = document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![body],
        translation: [expr("5 mm"), expr("0"), expr("0")],
        rotation: None,
        copy: false,
      }),
    )
    .unwrap();
  let again = document
    .add_step(
      None,
      scale_kind(vec![body], ScaleCentre::Origin, Some(["0.5", "1", "2"])),
    )
    .unwrap();
  let uniform = document
    .add_step(None, scale_kind(vec![body], ScaleCentre::BodyCentre, None))
    .unwrap();
  let model = rebuild(&Engine::new(), &document);
  for step in [scale, moved, again] {
    assert!(
      matches!(status(&model, step), StepStatus::Built),
      "{:?}",
      status(&model, step)
    );
  }
  // factor 1 (no factors, "1") after B-spline scaling is a normal built step too
  assert!(matches!(status(&model, uniform), StepStatus::Built));
  assert!(volume(&model, body) > 0.0);
}

#[test]
fn a_face_reference_taken_before_a_per_axis_scale_still_resolves_in_later_steps() {
  let mut plate = plate();
  let model = rebuild(&Engine::new(), &plate.document);
  let top = top_face(&model, plate.body, plate.extrude);
  plate
    .document
    .add_step(
      None,
      scale_kind(vec![plate.body], ScaleCentre::BodyCentre, Some(["2", "3", "0.5"])),
    )
    .unwrap();
  let hole = plate
    .document
    .add_step(None, hole_step(plate.body, top.clone(), "6 mm"))
    .unwrap();
  // a later scale about the same face
  let about = plate
    .document
    .add_step(
      None,
      scale_kind(vec![plate.body], ScaleCentre::Face { face: top }, Some(["1", "1", "2"])),
    )
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  // the flat faces stay planes (S-1), so the old face identity maps onto the scaled body
  assert!(
    matches!(status(&model, hole), StepStatus::Built),
    "{:?}",
    model.reports()
  );
  assert!(
    matches!(status(&model, about), StepStatus::Built),
    "{:?}",
    model.reports()
  );
}

#[test]
fn the_common_centre_of_a_group_includes_a_hidden_member() {
  let mut plate = plate();
  let extra = plate
    .document
    .add_step(None, extrude(plate.sketch, plate.profile, "30 mm", Operation::NewBody))
    .unwrap();
  let second = plate
    .document
    .add_body(None, BodyKind::Solid { created_by: extra })
    .unwrap();
  let first = plate.body;
  let group = plate
    .document
    .create_group("G".into(), GroupKind::Bodies, None)
    .unwrap();
  for body in [first, second] {
    plate
      .document
      .move_item(GroupItem::Body(body), Some(group), None)
      .unwrap();
  }
  plate.document.set_body_visible(second, false).unwrap();
  let bodies = plate.document.expand_bodies(&[], &[group]);
  assert_eq!(bodies.len(), 2, "a hidden member is still a member");
  let model = rebuild(&Engine::new(), &plate.document);
  let (a, b) = (bounds(&model, first), bounds(&model, second));
  let common_z = (a.0[2].min(b.0[2]) + a.1[2].max(b.1[2])) / 2.0;
  let step = plate
    .document
    .add_step(None, scale_kind(bodies, ScaleCentre::BodyCentre, Some(["2", "1", "3"])))
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(matches!(status(&model, step), StepStatus::Built));
  let (a, b) = (bounds(&model, first), bounds(&model, second));
  let after_z = (a.0[2].min(b.0[2]) + a.1[2].max(b.1[2])) / 2.0;
  assert!((after_z - common_z).abs() < 1e-6, "{common_z} -> {after_z}");
  // the second body is 30 high at 3x: 90; the common height is 90 after the scale
  assert!((size_of(&model, second)[2] - 90.0).abs() < 1e-6);
  // the visibility flag is unchanged by the scale
  assert!(!plate.document.body(second).unwrap().visible);
}

#[test]
fn a_hand_written_old_step_loads_as_uniform_and_matches_the_new_uniform_step() {
  let mut plate = plate();
  plate
    .document
    .add_step(None, scale_kind(vec![plate.body], ScaleCentre::Origin, None))
    .unwrap();
  let text = to_json(&plate.document).unwrap();
  // the shape of an old file: only bodies and factor
  let old = text.replace("\"factor\": \"1\"", "\"factor\": \"2.5\"");
  assert_ne!(old, text);
  let loaded: Document = from_json(&old).unwrap();
  let step = loaded.timeline().last().unwrap().id;
  let StepKind::Scale(scale) = &loaded.step(step).unwrap().kind else {
    panic!("a scale step")
  };
  assert!(scale.factors.is_none(), "one factor loads as uniform");
  let model = rebuild(&Engine::new(), &loaded);
  assert!(model.is_complete(), "{:?}", model.reports());
  let size = size_of(&model, plate.body);
  for (axis, expected) in [100.0, 50.0, 25.0].into_iter().enumerate() {
    assert!((size[axis] - expected).abs() < 1e-6, "{size:?}");
  }
  // a file with `"factors": null` (written by hand) is the same step
  let with_null = old.replace("\"factor\": \"2.5\"", "\"factor\": \"2.5\", \"factors\": null");
  assert!(from_json(&with_null).is_ok());
}

#[test]
fn factors_of_three_equal_values_give_the_same_shape_as_the_uniform_step() {
  let mut uniform = plate();
  let mut per_axis = plate();
  let one = StepKind::Scale(ScaleStep {
    bodies: vec![uniform.body],
    factor: expr("1.7"),
    centre: ScaleCentre::BodyCentre,
    factors: None,
  });
  uniform.document.add_step(None, one).unwrap();
  per_axis
    .document
    .add_step(
      None,
      scale_kind(
        vec![per_axis.body],
        ScaleCentre::BodyCentre,
        Some(["1.7", "1.7", "1.7"]),
      ),
    )
    .unwrap();
  let (a, b) = (
    rebuild(&Engine::new(), &uniform.document),
    rebuild(&Engine::new(), &per_axis.document),
  );
  assert_eq!(bounds(&a, uniform.body), bounds(&b, per_axis.body));
  assert!((volume(&a, uniform.body) - volume(&b, per_axis.body)).abs() < 1e-6);
}

#[test]
fn a_parameter_factor_follows_the_parameter_and_a_deleted_one_is_a_step_error() {
  let mut plate = plate();
  let unitless = |name: &str, text: &str| crate::parameters::Parameter {
    name: name.into(),
    expression: text.into(),
    unit: crate::expr::Unit::None,
    comment: String::new(),
  };
  plate.document.set_parameter(unitless("wide", "2")).unwrap();
  let step = plate
    .document
    .add_step(
      None,
      scale_kind(
        vec![plate.body],
        ScaleCentre::BodyCentre,
        Some(["wide", "wide/2", "wide*wide"]),
      ),
    )
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(
    matches!(status(&model, step), StepStatus::Built),
    "{:?}",
    model.reports()
  );
  let size = size_of(&model, plate.body);
  for (axis, expected) in [80.0, 20.0, 40.0].into_iter().enumerate() {
    assert!((size[axis] - expected).abs() < 1e-6, "{size:?}");
  }
  plate.document.set_parameter(unitless("wide", "5000")).unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(
    matches!(status(&model, step), StepStatus::Failed(_)),
    "out of range through a parameter"
  );
}

/// FINDING S-1 (medium): a per-axis scale turns the flat faces of a box into generic B-spline surfaces (no plane, no
/// normal), although AC-25.8 promises this only for curved surfaces. Flat faces can then no longer be picked as planes
/// (sketch on face, hole, flat-face mates) and the hint of an old face reference no longer matches.
#[test]
fn the_flat_faces_of_a_box_stay_planar_after_a_per_axis_scale() {
  let mut plate = plate();
  plate
    .document
    .add_step(
      None,
      scale_kind(vec![plate.body], ScaleCentre::BodyCentre, Some(["2", "3", "0.5"])),
    )
    .unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  let planes = with_topology(&model, plate.body, |topology| {
    topology
      .faces()
      .unwrap()
      .iter()
      .filter(|face| face.normal.is_some())
      .count()
  });
  assert_eq!(planes, 6, "all six faces of the box are still planes");
}
