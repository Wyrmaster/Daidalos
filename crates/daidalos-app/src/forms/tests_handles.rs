//! The handles of a dialog (FR-26) against the real form: what the Extrude editor declares, how a drag reaches the field and
//! the preview, how typing moves the handle, and how a formula locks it.

use std::sync::Arc;

use daidalos_model::document::{Document, StepKind};
use glam::{Vec2, Vec3};

use super::extrude::{DISTANCE, EXTENT, ExtrudeEditor, FLIP, SYMMETRIC};
use super::handles::{FormHandles, LOCKED_BY_FORMULA};
use super::session::{FormMode, FormSession};
use super::testkit::{preview_volume, real_form};
use crate::viewport::camera::Ray;
use crate::viewport::demo::build_demo;
use crate::viewport::handle_core::HandleHost;
use crate::viewport::handles::{
  HandleModel, HandleShape, HandleView, ScreenHandle, drag_along, line_parameter, place, snap, snap_step,
};
use std::rc::Rc;

fn sketch_document() -> Arc<Document> {
  Arc::clone(build_demo("sketch").unwrap().document())
}

fn form() -> Rc<FormSession> {
  real_form(ExtrudeEditor, sketch_document(), FormMode::Create)
}

fn only(host: &Rc<dyn HandleHost>) -> HandleModel {
  let mut handles = host.handles();
  assert_eq!(handles.len(), 1, "{handles:?}");
  handles.remove(0)
}

#[test]
fn the_extrude_arrow_sits_on_the_profile_normal_at_the_distance() {
  let form = form();
  let handle = only(&FormHandles::host(&form));
  assert_eq!((handle.id, handle.value, handle.locked), ("distance", 10.0, None));
  let HandleShape::Arrow { origin, direction } = handle.shape else {
    panic!("an arrow expected");
  };
  assert!(
    (direction - Vec3::Z).length() < 1e-5,
    "the sketch is on the XY plane: {direction:?}"
  );
  assert!(origin.length() < 1e-4, "the plate is centred on the origin: {origin:?}");
}

#[test]
fn flip_and_symmetric_move_the_grip_but_not_the_field() {
  let form = form();
  let host = FormHandles::host(&form);
  form.set_bool(FLIP, true);
  assert_eq!(only(&host).value, -10.0);
  form.set_bool(SYMMETRIC, true);
  assert_eq!(only(&host).value, -5.0, "half of the distance, on the flipped side");
  host.set_value("distance", -8.0);
  assert_eq!(
    form.values().text(DISTANCE),
    "16 mm",
    "the field holds the whole distance"
  );
}

#[test]
fn a_drag_writes_the_field_and_the_preview_follows() {
  let form = form();
  let host = FormHandles::host(&form);
  host.set_value("distance", 7.0);
  assert_eq!(form.values().text(DISTANCE), "7 mm");
  assert!(form.is_dirty());
  assert!((preview_volume(&form) - 40.0 * 20.0 * 7.0).abs() < 1e-3);
  assert_eq!(only(&host).value, 7.0, "the handle is where the field says");
}

#[test]
fn typing_in_the_field_moves_the_handle_and_a_negative_drag_reverses() {
  let form = form();
  let host = FormHandles::host(&form);
  form.set_text(DISTANCE, "25");
  assert_eq!(only(&host).value, 25.0);
  host.set_value("distance", -4.0);
  assert_eq!(
    form.values().text(DISTANCE),
    "-4 mm",
    "through zero: a negative distance"
  );
  assert!((preview_volume(&form) - 40.0 * 20.0 * 4.0).abs() < 1e-3);
  assert!(form.view().can_confirm);
}

#[test]
fn a_field_with_a_parameter_or_a_formula_is_never_overwritten() {
  let form = form();
  let host = FormHandles::host(&form);
  form.set_text(DISTANCE, "height * 2");
  let handle = only(&host);
  assert_eq!(handle.locked.as_deref(), Some(LOCKED_BY_FORMULA));
  assert_eq!(handle.value, 10.0, "still drawn at the value of the formula");
  host.set_value("distance", 3.0);
  assert_eq!(form.values().text(DISTANCE), "height * 2");
  form.set_text(DISTANCE, "height");
  assert!(only(&host).locked.is_some(), "a bare parameter is a formula too");
  form.set_text(DISTANCE, "6");
  assert!(only(&host).locked.is_none(), "a plain number is free again");
}

#[test]
fn handles_follow_the_extent_and_the_text() {
  let form = form();
  let host = FormHandles::host(&form);
  form.set_choice(EXTENT, 1);
  assert!(host.handles().is_empty(), "through all has no distance");
  form.set_choice(EXTENT, 0);
  assert_eq!(host.handles().len(), 1);
  form.set_text(DISTANCE, "");
  assert!(host.handles().is_empty(), "no value, nothing to place");
  host.set_value("nothing", 1.0);
  assert_eq!(form.values().text(DISTANCE), "", "an unknown handle writes nothing");
}

#[test]
fn a_pointer_drag_goes_through_snapping_into_the_field_and_the_committed_step() {
  // The arrow is end-on from straight above, so look from the side: x is the depth, z goes up the screen.
  let side = |point: Vec3| Some(Vec2::new(300.0 + point.y * 4.0, 300.0 - point.z * 4.0));
  let view = HandleView {
    project: &side,
    pixel_size: &|_| 0.25,
    view_direction: &|_| -Vec3::X,
  };
  let (model, engine) = crate::viewport::demo::build_demo_with_engine("sketch").unwrap();
  let session = crate::session::Session::new();
  session.load_built(engine, model);
  let form = real_form(ExtrudeEditor, session.document(), FormMode::Create);
  let host = FormHandles::host(&form);
  let handle = only(&host);
  let Some(ScreenHandle::Arrow(arrow)) = place(&handle, &view) else {
    panic!("an arrow expected");
  };
  // Grab the arrow and move the pointer 31 pixels up: 7.75 mm more, snapped to the 0.5 mm grid.
  let (grab, now) = (arrow.grip, arrow.grip + Vec2::new(0.0, -31.0));
  let ray = |at: Vec2| Ray {
    origin: Vec3::new(50.0, (at.x - 300.0) / 4.0, (300.0 - at.y) / 4.0),
    direction: -Vec3::X,
  };
  let HandleShape::Arrow { origin, direction } = handle.shape else {
    panic!("an arrow expected");
  };
  let grabbed = line_parameter(origin, direction, &ray(grab)).unwrap();
  let raw = drag_along((origin, direction), (handle.value, grabbed), &ray(now)).unwrap();
  assert!((raw - 17.75).abs() < 1e-3, "{raw}");
  host.set_value(handle.id, snap(raw, snap_step(handle.unit, 0.5, false)));
  assert_eq!(form.values().text(DISTANCE), "18 mm");
  // Ctrl: fine steps of a twentieth of a mm.
  host.set_value(handle.id, snap(raw, snap_step(handle.unit, 0.5, true)));
  assert_eq!(form.values().text(DISTANCE), "17.75 mm");
  let command = form.confirm().unwrap();
  command.execute(&session).unwrap();
  let document = session.document();
  let StepKind::Extrude(step) = &document.timeline().last().unwrap().kind else {
    panic!("an extrude step");
  };
  let daidalos_model::document::Extent::Distance { distance } = &step.extent else {
    panic!("a distance");
  };
  assert_eq!(distance.as_str(), "17.75 mm");
}

// ----- Revolve and the offset plane (T-120) -----

mod revolve_and_plane {
  use daidalos_model::document::{AxisRef, OriginAxis, OriginPlane, PlaneRef};

  use super::*;
  use crate::forms::construct::{BASE, PlaneEditor};
  use crate::forms::field::RefValue;
  use crate::forms::revolve::{self, RevolveEditor};

  fn revolve_form() -> Rc<FormSession> {
    let form = real_form(RevolveEditor, sketch_document(), FormMode::Create);
    form.set_refs(
      revolve::AXIS,
      vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Y })],
    );
    form
  }

  #[test]
  fn a_full_turn_has_no_ring_and_an_angle_has_one_about_the_axis() {
    let form = revolve_form();
    let host = FormHandles::host(&form);
    assert!(host.handles().is_empty(), "a full turn is the default");
    form.set_bool(revolve::FULL, false);
    let ring = only(&host);
    let HandleShape::Ring { center, axis } = ring.shape else {
      panic!("a ring expected");
    };
    assert!((axis - Vec3::Y).length() < 1e-5);
    assert!(
      center.x.abs() < 1e-4 && center.z.abs() < 1e-4,
      "on the axis: {center:?}"
    );
    assert!(
      (ring.value - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
      "90 degrees: {}",
      ring.value
    );
  }

  #[test]
  fn dragging_the_ring_writes_degrees_and_a_formula_locks_it() {
    let form = revolve_form();
    form.set_bool(revolve::FULL, false);
    let host = FormHandles::host(&form);
    host.set_value(revolve::ANGLE, std::f64::consts::PI);
    assert_eq!(form.values().text(revolve::ANGLE), "180 deg");
    form.set_text(revolve::ANGLE, "45 deg + 45 deg");
    assert!(only(&host).locked.is_some());
    host.set_value(revolve::ANGLE, 1.0);
    assert_eq!(form.values().text(revolve::ANGLE), "45 deg + 45 deg");
  }

  #[test]
  fn the_offset_plane_arrow_follows_the_base_plane_normal() {
    let form = real_form(PlaneEditor, sketch_document(), FormMode::Create);
    let host = FormHandles::host(&form);
    assert!(host.handles().is_empty(), "no base plane yet");
    form.set_refs(BASE, vec![RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xy })]);
    let arrow = only(&host);
    let HandleShape::Arrow { origin, direction } = arrow.shape else {
      panic!("an arrow expected");
    };
    assert!(origin.length() < 1e-5 && (direction - Vec3::Z).length() < 1e-5);
    assert_eq!(arrow.value, 10.0);
    host.set_value("distance", -3.5);
    assert_eq!(form.values().text("distance"), "-3.5 mm");
  }
}

// ----- Move and Rotate (T-121) -----

mod move_and_rotate {
  use daidalos_model::document::{AxisRef, BodyId, OriginAxis, OriginPlane, PlaneRef};

  use super::*;
  use crate::forms::field::RefValue;
  use crate::forms::testkit::{Kit, rebuilt};
  use crate::forms::transform::{self, MoveEditor};

  /// A 40 x 20 x 10 block from x = 10 (centre at 30, 10, 5), and a move form on it with the model of the dialog opening.
  fn form_on_block() -> (Rc<FormSession>, Vec<BodyId>) {
    let mut kit = Kit::new();
    let plane = PlaneRef::Origin { plane: OriginPlane::Xy };
    let (_, _, body) = kit.block(plane, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
    let model = rebuilt(&kit.document);
    let form = real_form(MoveEditor, kit.shared(), FormMode::Create);
    form.set_base_model(Some(model));
    form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
    (form, vec![body])
  }

  fn arrow_of(model: &HandleModel) -> (Vec3, Vec3) {
    let HandleShape::Arrow { origin, direction } = model.shape else {
      panic!("an arrow expected");
    };
    (origin, direction)
  }

  #[test]
  fn three_arrows_sit_at_the_centre_of_the_bodies_and_only_write_their_own_field() {
    let (form, _) = form_on_block();
    let host = FormHandles::host(&form);
    let handles = host.handles();
    assert_eq!(
      handles.iter().map(|handle| handle.id).collect::<Vec<_>>(),
      ["x", "y", "z"]
    );
    for (handle, direction) in handles.iter().zip([Vec3::X, Vec3::Y, Vec3::Z]) {
      let (origin, found) = arrow_of(handle);
      assert!((origin - Vec3::new(30.0, 10.0, 5.0)).length() < 1e-3, "{origin:?}");
      assert!((found - direction).length() < 1e-6);
    }
    host.set_value("y", 12.5);
    let values = form.values();
    assert_eq!(
      (values.text("x"), values.text("y"), values.text("z")),
      ("0 mm", "12.5 mm", "0 mm")
    );
    form.set_text("z", "4");
    assert_eq!(host.handles()[2].value, 4.0, "typing moves the arrow");
  }

  #[test]
  fn each_axis_can_be_locked_by_a_formula_on_its_own() {
    let (form, _) = form_on_block();
    let host = FormHandles::host(&form);
    form.set_text("x", "2 * 3");
    let locked: Vec<bool> = host.handles().iter().map(|handle| handle.locked.is_some()).collect();
    assert_eq!(locked, [true, false, false]);
    host.set_value("x", 9.0);
    host.set_value("z", 9.0);
    assert_eq!(form.values().text("x"), "2 * 3");
    assert_eq!(form.values().text("z"), "9 mm");
  }

  #[test]
  fn no_bodies_no_handles_and_the_ring_needs_rotate_and_an_axis() {
    let (form, _) = form_on_block();
    let host = FormHandles::host(&form);
    form.set_refs(transform::BODIES, Vec::new());
    assert!(host.handles().is_empty());
    let (form, _) = form_on_block();
    let host = FormHandles::host(&form);
    form.set_refs(
      transform::AXIS,
      vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Z })],
    );
    assert_eq!(host.handles().len(), 3, "Rotate is off");
    form.set_bool(transform::ROTATE, true);
    let handles = host.handles();
    let ring = handles.last().unwrap();
    assert_eq!(ring.id, "angle");
    let HandleShape::Ring { center, axis } = ring.shape else {
      panic!("a ring expected");
    };
    assert!(
      center.x.abs() < 1e-4 && center.y.abs() < 1e-4,
      "on the z axis: {center:?}"
    );
    assert!((center.z - 5.0).abs() < 1e-3 && (axis - Vec3::Z).length() < 1e-6);
    host.set_value("angle", std::f64::consts::FRAC_PI_2);
    assert_eq!(form.values().text("angle"), "90 deg");
  }

  #[test]
  fn two_bodies_share_one_centre_of_their_common_box() {
    let mut kit = Kit::new();
    let plane = PlaneRef::Origin { plane: OriginPlane::Xy };
    let (_, _, first) = kit.block(plane.clone(), (0.0, 0.0), (10.0, 10.0), "10 mm", "A");
    let (_, _, second) = kit.block(plane, (30.0, 0.0), (10.0, 10.0), "10 mm", "B");
    let model = rebuilt(&kit.document);
    let form = real_form(MoveEditor, kit.shared(), FormMode::Create);
    form.set_base_model(Some(model));
    form.set_refs(transform::BODIES, vec![RefValue::Body(first), RefValue::Body(second)]);
    let (origin, _) = arrow_of(&FormHandles::host(&form).handles()[0]);
    assert!((origin - Vec3::new(20.0, 5.0, 5.0)).length() < 1e-3, "{origin:?}");
  }
}

// ----- Scale, Fillet, Chamfer, Shell, Hole and Pattern (T-122) -----

mod the_rest {
  use daidalos_model::document::{AxisRef, BodyId, OriginAxis, OriginPlane, PlaneRef, StepId};

  use super::*;
  use crate::forms::dressup::{self, DressUpEditor};
  use crate::forms::field::RefValue;
  use crate::forms::hole::{self, HoleEditor};
  use crate::forms::pattern::{self, PatternEditor};
  use crate::forms::shell::{self, ShellEditor};
  use crate::forms::testkit::{Kit, edges_where, faces_where, rebuilt};
  use crate::forms::transform::{self, ScaleEditor};

  const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

  /// The block 10..50 x 0..20 x 0..10, its model, its step and its body.
  fn block() -> (Kit, Arc<daidalos_model::rebuild::Model>, StepId, BodyId) {
    let mut kit = Kit::new();
    let (_, step, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
    let model = rebuilt(&kit.document);
    (kit, model, step, body)
  }

  fn arrow_of(model: &HandleModel) -> (Vec3, Vec3) {
    let HandleShape::Arrow { origin, direction } = model.shape else {
      panic!("an arrow expected");
    };
    (origin, direction)
  }

  fn scale_form() -> (Rc<FormSession>, Rc<dyn HandleHost>) {
    let (kit, model, _, body) = block();
    let form = real_form(ScaleEditor, kit.shared(), FormMode::Create);
    form.set_base_model(Some(model));
    form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
    let host = FormHandles::host(&form);
    (form, host)
  }

  #[test]
  fn a_uniform_scale_has_one_arrow_from_the_centre_to_the_far_corner_that_sets_the_factor() {
    let (form, host) = scale_form();
    let arrow = only(&host);
    let (origin, direction) = arrow_of(&arrow);
    let corner = Vec3::new(20.0, 10.0, 5.0);
    assert!((origin - Vec3::new(30.0, 10.0, 5.0)).length() < 1e-3);
    assert!((direction - corner.normalize()).length() < 1e-4);
    assert!(
      (arrow.value - 2.0 * f64::from(corner.length())).abs() < 1e-3,
      "factor 2: {}",
      arrow.value
    );
    host.set_value("factor", 1.5 * f64::from(corner.length()));
    assert_eq!(form.values().text("factor"), "1.5");
    host.set_value("factor", 0.7041 * f64::from(corner.length()));
    assert_eq!(form.values().text("factor"), "0.7", "hundredths");
  }

  #[test]
  fn a_scale_that_is_not_uniform_has_three_arrows_one_per_factor() {
    let (form, host) = scale_form();
    form.set_bool(transform::UNIFORM, false);
    let handles = host.handles();
    assert_eq!(
      handles.iter().map(|handle| handle.id).collect::<Vec<_>>(),
      ["factor-x", "factor-y", "factor-z"]
    );
    host.set_value("factor-y", 20.0);
    let values = form.values();
    assert_eq!(values.text("factor-x"), "1");
    assert_eq!(
      values.text("factor-y"),
      "2",
      "the far side of y is 10 mm from the centre"
    );
    form.set_text("factor-z", "2 * 1");
    assert!(host.handles()[2].locked.is_some() && host.handles()[0].locked.is_none());
  }

  #[test]
  fn the_scale_arrow_starts_at_the_chosen_fixed_point() {
    let (form, host) = scale_form();
    form.set_choice(transform::ABOUT, 1);
    let arrow = only(&host);
    let (origin, _) = arrow_of(&arrow);
    assert!(origin.length() < 1e-5, "the coordinate origin: {origin:?}");
    // The reference is the farthest corner (50, 20, 10), not the one nearest the origin: factor 2 is twice its distance.
    let far = Vec3::new(50.0, 20.0, 10.0).length();
    assert!((arrow.value - 2.0 * f64::from(far)).abs() < 1e-2, "{}", arrow.value);
  }

  #[test]
  fn handles_never_write_a_value_the_field_refuses() {
    let (form, host) = scale_form();
    host.set_value("factor", 0.0);
    assert_eq!(
      form.values().text("factor"),
      "0.001",
      "the range of the factor starts at 0.001"
    );
    host.set_value("factor", -50.0);
    assert_eq!(form.values().text("factor"), "0.001");

    let (kit, model, step, body) = block();
    let edge = edges_where(&model, body, step, |hint| (hint.centroid[2] - 10.0).abs() < 1e-6);
    let fillet = real_form(DressUpEditor::fillet(), kit.shared(), FormMode::Create);
    fillet.set_refs(dressup::EDGES, edge);
    FormHandles::host(&fillet).set_value("size", -4.0);
    assert!(!fillet.values().text(dressup::SIZE).starts_with('-'));

    let top = faces_where(&model, body, step, |hint| {
      hint.normal.is_some_and(|normal| normal[2] > 0.999)
    });
    let hole = real_form(HoleEditor, kit.shared(), FormMode::Create);
    hole.set_refs(hole::FACE, top.clone());
    FormHandles::host(&hole).set_value("depth", -2.0);
    assert!(
      !hole.values().text(hole::DEPTH).starts_with('-'),
      "{}",
      hole.values().text(hole::DEPTH)
    );
    let shell = real_form(ShellEditor, kit.shared(), FormMode::Create);
    shell.set_refs(shell::FACES, top);
    FormHandles::host(&shell).set_value("thickness", -1.0);
    assert!(!shell.values().text(shell::THICKNESS).starts_with('-'));
  }

  #[test]
  fn fillet_and_chamfer_have_an_arrow_at_the_first_edge() {
    let (kit, model, step, body) = block();
    let edge = edges_where(&model, body, step, |hint| {
      (hint.centroid[2] - 10.0).abs() < 1e-6 && (hint.centroid[1]).abs() < 1e-6
    });
    for editor in [DressUpEditor::fillet(), DressUpEditor::chamfer()] {
      let form = real_form(editor, kit.shared(), FormMode::Create);
      let host = FormHandles::host(&form);
      assert!(host.handles().is_empty(), "no edge picked");
      form.set_refs(dressup::EDGES, edge.clone());
      let arrow = only(&host);
      let (origin, direction) = arrow_of(&arrow);
      assert!((origin - Vec3::new(30.0, 0.0, 10.0)).length() < 1e-3, "{origin:?}");
      assert!(
        direction.dot(Vec3::X).abs() < 1e-5,
        "across the edge, which runs along x: {direction:?}"
      );
      host.set_value("size", 2.5);
      assert_eq!(form.values().text(dressup::SIZE), "2.5 mm");
    }
  }

  #[test]
  fn shell_and_hole_have_an_arrow_into_the_body_from_the_face() {
    let (kit, model, step, body) = block();
    let top = faces_where(&model, body, step, |hint| {
      hint.normal.is_some_and(|normal| normal[2] > 0.999)
    });
    let form = real_form(ShellEditor, kit.shared(), FormMode::Create);
    form.set_refs(shell::FACES, top.clone());
    let host = FormHandles::host(&form);
    let (origin, direction) = arrow_of(&only(&host));
    assert!((origin - Vec3::new(30.0, 10.0, 10.0)).length() < 1e-3, "{origin:?}");
    assert!((direction + Vec3::Z).length() < 1e-5, "into the body: {direction:?}");
    host.set_value("thickness", 3.0);
    assert_eq!(form.values().text(shell::THICKNESS), "3 mm");

    let form = real_form(HoleEditor, kit.shared(), FormMode::Create);
    let host = FormHandles::host(&form);
    form.set_refs(hole::FACE, top);
    let (_, direction) = arrow_of(&only(&host));
    assert!((direction + Vec3::Z).length() < 1e-5);
    host.set_value("depth", 6.0);
    assert_eq!(form.values().text(hole::DEPTH), "6 mm");
    form.set_choice(hole::DEPTH_MODE, 1);
    assert!(host.handles().is_empty(), "through all has no depth");
  }

  #[test]
  fn a_linear_pattern_has_an_arrow_per_direction_for_its_spacing() {
    let (kit, model, _, body) = block();
    let form = real_form(PatternEditor, kit.shared(), FormMode::Create);
    form.set_base_model(Some(model));
    let host = FormHandles::host(&form);
    assert!(host.handles().is_empty(), "no direction yet");
    form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
    form.set_refs(
      pattern::DIRECTION_A,
      vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::X })],
    );
    let (origin, direction) = arrow_of(&only(&host));
    assert!((origin - Vec3::new(30.0, 10.0, 5.0)).length() < 1e-3, "{origin:?}");
    assert!((direction - Vec3::X).length() < 1e-6);
    host.set_value("spacing_a", 55.0);
    assert_eq!(form.values().text(pattern::SPACING_A), "55 mm");
    form.set_bool(pattern::SECOND, true);
    form.set_refs(
      pattern::DIRECTION_B,
      vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Y })],
    );
    let handles = host.handles();
    assert_eq!(
      handles.iter().map(|handle| handle.id).collect::<Vec<_>>(),
      ["spacing_a", "spacing_b"]
    );
    host.set_value("spacing_b", 30.0);
    assert_eq!(
      form.values().text(pattern::SPACING_A),
      "55 mm",
      "each arrow only changes its own field"
    );
    assert_eq!(form.values().text(pattern::SPACING_B), "30 mm");
    form.set_choice(pattern::KIND, 1);
    assert!(host.handles().is_empty(), "a circular pattern has no spacing");
  }
}
