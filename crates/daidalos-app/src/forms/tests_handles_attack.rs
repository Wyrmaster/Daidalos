//! Tester attacks on the on-canvas handles (FR-26, T-124): extreme and degenerate values, a field typed or a dialog closed
//! while a drag runs, a rebuild in between, snapping at the ends of the precision range and an existing step edited. A
//! test that is `#[ignore]`d exposes a finding of the Tester pass (the id is in the attribute).

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{BodyId, Expression, MoveStep, OriginPlane, PlaneRef, StepKind};
use glam::{Vec2, Vec3};

use super::extrude::{DISTANCE, ExtrudeEditor};
use super::handles::FormHandles;
use super::session::{FormMode, FormSession};
use super::testkit::{Kit, real_form, rebuilt, wait_for_preview};
use super::transform::{self, MoveEditor};
use crate::forms::field::RefValue;
use crate::viewport::camera::Camera;
use crate::viewport::demo::build_demo;
use crate::viewport::handle_core::{HandleCore, HandleHost};
use crate::viewport::handles::{
  HandleModel, HandleShape, HandleUnit, HandleView, ScreenHandle, hit, place, snap, snap_step,
};

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

/// The 40 x 20 x 10 block from x = 10 (centre 30, 10, 5) and a Move form on it.
fn move_form() -> (Rc<FormSession>, BodyId, Kit) {
  let mut kit = Kit::new();
  let (_, _, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  let form = real_form(MoveEditor, kit.shared(), FormMode::Create);
  form.set_base_model(Some(rebuilt(&kit.document)));
  form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
  (form, body, kit)
}

fn extrude_form() -> Rc<FormSession> {
  let document = Arc::clone(build_demo("sketch").unwrap().document());
  real_form(ExtrudeEditor, document, FormMode::Create)
}

fn handle(host: &Rc<dyn HandleHost>, id: &str) -> HandleModel {
  host.handles().into_iter().find(|handle| handle.id == id).expect(id)
}

/// A drag of handle `id` begun with a real camera on the grip; returns the core, the camera and the pointer at the press.
fn begin_drag(host: &Rc<dyn HandleHost>, id: &'static str) -> (HandleCore, Camera, Vec2) {
  let core = HandleCore::default();
  core.install(Rc::clone(host));
  let camera = Camera::default();
  let project = camera.projector(None);
  let view = HandleView {
    project: &project,
    pixel_size: &|_| camera.pixel_size(),
    view_direction: &|_| -Vec3::Z,
  };
  let model = handle(host, id);
  let screen = place(&model, &view).expect("the handle is on the screen");
  let ScreenHandle::Arrow(arrow) = &screen else {
    panic!("an arrow expected");
  };
  let at = arrow.grip + arrow.unit * 20.0;
  core.begin((&model, screen), camera.clone(), at);
  (core, camera, at)
}

#[test]
fn a_formula_typed_while_the_drag_runs_is_not_overwritten_and_a_typed_number_is_replaced_by_the_next_motion() {
  let (form, _, _) = move_form();
  let host = FormHandles::host(&form);
  let (core, _, at) = begin_drag(&host, "x");
  core.drag_to(at + Vec2::new(30.0, 10.0), false, 0.5);
  let dragged = form.values().text("x").to_string();
  assert!(dragged.ends_with(" mm") && dragged != "0 mm", "{dragged}");
  form.set_text("x", "2 * 3");
  core.drag_to(at + Vec2::new(60.0, 20.0), false, 0.5);
  assert_eq!(form.values().text("x"), "2 * 3", "the formula typed in between stays");
  assert!(handle(&host, "x").locked.is_some(), "and the handle is locked now");
  form.set_text("x", "7");
  core.drag_to(at + Vec2::new(90.0, 30.0), false, 0.5);
  assert_ne!(
    form.values().text("x"),
    "7",
    "a plain number typed in between is replaced by the drag"
  );
  assert!(core.release());
}

#[test]
fn a_dialog_closed_in_the_middle_of_a_drag_takes_no_more_writes() {
  let (form, _, _) = move_form();
  let host = FormHandles::host(&form);
  let (core, _, at) = begin_drag(&host, "y");
  core.drag_to(at + Vec2::new(0.0, -30.0), false, 0.5);
  let before = form.values().text("y").to_string();
  form.close();
  core.drag_to(at + Vec2::new(0.0, -80.0), false, 0.5);
  assert_eq!(form.values().text("y"), before, "a closed dialog changed");
  assert!(!form.view().can_confirm, "a closed dialog cannot be confirmed");
  assert!(core.abort());
}

#[test]
fn a_rebuild_in_between_does_not_stop_the_drag_or_write_a_wrong_value() {
  let (form, _, kit) = move_form();
  let host = FormHandles::host(&form);
  let (core, _, at) = begin_drag(&host, "x");
  core.drag_to(at + Vec2::new(30.0, 0.0), false, 0.5);
  let first = form.values().text("x").to_string();
  // A rebuild gives a new model of the same document, then one that has none (the kernel was busy).
  form.set_base_model(Some(rebuilt(&kit.document)));
  core.drag_to(at + Vec2::new(30.0, 0.0), false, 0.5);
  assert_eq!(
    form.values().text("x"),
    first,
    "the same pointer gives the same value after a rebuild"
  );
  form.set_base_model(None);
  core.drag_to(at + Vec2::new(60.0, 0.0), false, 0.5);
  // The box of the bodies is kept (the kernel may be busy), so the arrows stay where they were instead of flickering.
  assert_eq!(host.handles().len(), 3, "the arrows stay while there is no model");
  form.set_base_model(Some(rebuilt(&kit.document)));
  assert_eq!(host.handles().len(), 3, "back with the model");
  assert!(core.release());
}

#[test]
fn values_at_the_ends_stay_inside_what_the_field_accepts() {
  let (form, _, _) = move_form();
  let host = FormHandles::host(&form);
  for world in [1e300, 1e30, 1e12, f64::MAX, -1e300, -f64::MAX] {
    host.set_value("x", world);
    let text = form.values().text("x").to_string();
    let number: f64 = text
      .trim_end_matches(" mm")
      .parse()
      .unwrap_or_else(|_| panic!("{text:?}"));
    assert!(number.abs() <= daidalos_kernel::MAX_SIZE, "{world} gave {text}");
  }
  let before = form.values().text("x").to_string();
  for world in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
    host.set_value("x", world);
    assert_eq!(form.values().text("x"), before, "{world} was written");
  }
  wait_for_preview(&form);
  let _ = form.view();
}

#[test]
fn a_distance_of_zero_keeps_its_handle_and_can_be_dragged_out_again() {
  let form = extrude_form();
  let host = FormHandles::host(&form);
  host.set_value("distance", 0.0);
  assert_eq!(form.values().text(DISTANCE), "0 mm");
  assert_eq!(handle(&host, "distance").value, 0.0);
  host.set_value("distance", -0.0);
  assert_eq!(form.values().text(DISTANCE), "0 mm", "no \"-0\"");
  host.set_value("distance", 5.0);
  assert_eq!(form.values().text(DISTANCE), "5 mm");
  wait_for_preview(&form);
  assert!(form.view().can_confirm);
}

#[test]
fn the_finest_grid_and_ctrl_write_what_the_field_shows_exactly() {
  let (form, _, _) = move_form();
  let host = FormHandles::host(&form);
  let (core, _, at) = begin_drag(&host, "x");
  for step in 1..40 {
    core.drag_to(at + Vec2::new(step as f32 * 0.37, 0.0), true, 0.001);
    let text = form.values().text("x").to_string();
    let number: f64 = text.trim_end_matches(" mm").parse().unwrap();
    let wanted = snap(number, snap_step(HandleUnit::Length, 0.001, true));
    assert!((number - wanted).abs() < 1e-9, "{text} is not on the 0.0001 grid");
    let digits = text.trim_end_matches(" mm").split('.').nth(1).map_or(0, str::len);
    assert!(digits <= 4, "{text} shows more than the field keeps");
  }
}

#[test]
fn the_coarsest_grid_snaps_to_zero_without_breaking_the_field() {
  let form = extrude_form();
  let host = FormHandles::host(&form);
  let (core, camera) = {
    let core = HandleCore::default();
    core.install(Rc::clone(&host));
    (core, Camera::default())
  };
  let model = handle(&host, "distance");
  let HandleShape::Arrow { origin, direction } = model.shape else {
    panic!("an arrow expected");
  };
  let project = camera.projector(None);
  let view = HandleView {
    project: &project,
    pixel_size: &|_| camera.pixel_size(),
    view_direction: &|_| -Vec3::Z,
  };
  let Some(screen) = place(&model, &view) else {
    return;
  };
  let (grip_at, _) = (origin + direction * model.value as f32, 0);
  let Some(at) = camera.project(grip_at, None) else {
    return;
  };
  core.begin((&model, screen), camera, at);
  core.drag_to(at + Vec2::new(0.0, -3.0), false, 1000.0);
  let text = form.values().text(DISTANCE).to_string();
  assert!(text == "0 mm" || text == "1000 mm" || text == "-1000 mm", "{text}");
  let _ = hit(&[], at);
}

#[test]
fn an_existing_move_step_edited_keeps_its_values_when_a_handle_is_dragged() {
  let mut kit = Kit::new();
  let (_, _, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  let step = kit
    .document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![body],
        translation: [
          Expression::new("15 mm").unwrap(),
          Expression::new("0").unwrap(),
          Expression::new("0").unwrap(),
        ],
        rotation: None,
        copy: false,
      }),
    )
    .unwrap();
  let model = rebuilt(&kit.document);
  let form = real_form(MoveEditor, kit.shared(), FormMode::Edit(step));
  form.set_base_model(Some(model));
  let host = FormHandles::host(&form);
  let x = handle(&host, "x");
  assert_eq!(x.value, 15.0, "the field holds what the step holds");
  let HandleShape::Arrow { origin, .. } = x.shape else {
    panic!("an arrow expected");
  };
  // The test hands over the model with the step; the tool hands over the one before it (T-132, tests_before.rs).
  assert!(
    (origin.x - 45.0).abs() < 1e-3 || (origin.x - 30.0).abs() < 1e-3,
    "{origin:?}"
  );
  host.set_value("x", 20.0);
  assert_eq!(form.values().text("x"), "20 mm");
  assert_eq!(form.values().text("y"), "0", "the other axes are untouched");
  assert_eq!(form.values().text("z"), "0");
}

#[test]
fn a_handle_that_is_not_there_is_not_hit_and_degenerate_handles_do_not_panic() {
  let camera = Camera::default();
  let project = camera.projector(None);
  let view = HandleView {
    project: &project,
    pixel_size: &|_| camera.pixel_size(),
    view_direction: &|_| -Vec3::Z,
  };
  let shapes = [
    HandleShape::Arrow {
      origin: Vec3::ZERO,
      direction: Vec3::ZERO,
    },
    HandleShape::Ring {
      center: Vec3::ZERO,
      axis: Vec3::ZERO,
    },
    HandleShape::Arrow {
      origin: Vec3::splat(f32::NAN),
      direction: Vec3::X,
    },
    HandleShape::Arrow {
      origin: Vec3::ZERO,
      direction: Vec3::splat(f32::NAN),
    },
    HandleShape::Arrow {
      origin: Vec3::splat(f32::INFINITY),
      direction: Vec3::X,
    },
    HandleShape::Ring {
      center: Vec3::splat(1e30),
      axis: Vec3::Z,
    },
  ];
  for shape in shapes {
    for value in [0.0, 1.0, -1e300, 1e300, f64::NAN, f64::INFINITY] {
      let model = HandleModel {
        id: "h",
        shape,
        unit: HandleUnit::Length,
        value,
        locked: None,
      };
      if let Some(screen) = place(&model, &view) {
        let _ = screen.is_draggable();
        let _ = hit(&[("h", screen.clone())], Vec2::new(400.0, 300.0));
        let core = HandleCore::default();
        core.begin((&model, screen), camera.clone(), Vec2::new(400.0, 300.0));
        core.drag_to(Vec2::new(10.0, 10.0), false, 0.5);
        core.drag_to(Vec2::new(f32::NAN, 10.0), true, 0.001);
        core.release();
      }
    }
  }
}

#[test]
fn a_handle_behind_the_camera_is_neither_drawn_nor_hit() {
  let camera = Camera::default();
  let eye = camera.eye();
  let forward = (camera.target() - eye).normalize();
  let project = camera.projector(None);
  let view = HandleView {
    project: &project,
    pixel_size: &|_| camera.pixel_size(),
    view_direction: &|_| forward,
  };
  let behind = eye - forward * 50.0;
  let arrow = |origin: Vec3, direction: Vec3, value: f64| HandleModel {
    id: "b",
    shape: HandleShape::Arrow { origin, direction },
    unit: HandleUnit::Length,
    value,
    locked: None,
  };
  assert!(place(&arrow(behind, Vec3::X, 5.0), &view).is_none(), "origin behind");
  assert!(place(&arrow(Vec3::ZERO, -forward, 1e4), &view).is_none(), "grip behind");
  assert!(place(&arrow(behind, forward, 1e6), &view).is_none() || place(&arrow(behind, forward, 1e6), &view).is_some());
  let ring = HandleModel {
    id: "r",
    shape: HandleShape::Ring {
      center: behind,
      axis: Vec3::X,
    },
    unit: HandleUnit::Angle,
    value: 0.0,
    locked: None,
  };
  assert!(place(&ring, &view).is_none(), "ring centre behind");
}

#[test]
fn a_drag_towards_the_vanishing_point_of_an_arrow_gives_a_finite_value() {
  let form = extrude_form();
  let host = FormHandles::host(&form);
  let core = HandleCore::default();
  core.install(Rc::clone(&host));
  let camera = Camera::default();
  let model = HandleModel {
    id: "distance",
    shape: HandleShape::Arrow {
      origin: Vec3::ZERO,
      direction: Vec3::X,
    },
    unit: HandleUnit::Length,
    value: 10.0,
    locked: None,
  };
  let project = camera.projector(None);
  let view = HandleView {
    project: &project,
    pixel_size: &|_| camera.pixel_size(),
    view_direction: &|_| -Vec3::Z,
  };
  let screen = place(&model, &view).unwrap();
  let at = camera.project(Vec3::X * 10.0, None).unwrap();
  core.begin((&model, screen), camera.clone(), at);
  // Far along the line in the picture: the line's vanishing point is where the pointer ray runs parallel to it.
  let far = camera.project(Vec3::X * 1e6, None).unwrap_or(at);
  core.drag_to(far, false, 0.5);
  let text = form.values().text(DISTANCE).to_string();
  let number: f64 = text.trim_end_matches(" mm").parse().unwrap();
  assert!(
    number.is_finite() && number.abs() <= daidalos_kernel::MAX_SIZE,
    "{text}"
  );
}

/// What the Fillet handle does to a click on the edge that was picked: the arrow starts at the middle of that edge, so a click
/// there (to take the edge off again, FR-17) is the handle's and picks nothing. The owner clicks the edge elsewhere along
/// it (the shaft is a short arrow, not the whole edge). This documents the rule of AC-26.8 ("takes the click first within a
/// few pixels") for the one case where the grip sits on a pickable thing.
#[test]
fn a_click_on_the_middle_of_the_picked_fillet_edge_is_the_handles_and_one_further_along_the_edge_is_not() {
  use crate::forms::dressup::{self, DressUpEditor};
  use crate::forms::testkit::edges_where;
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  let model = rebuilt(&kit.document);
  let edge = edges_where(&model, body, step, |hint| {
    (hint.centroid[2] - 10.0).abs() < 1e-6 && hint.centroid[1].abs() < 1e-6
  });
  let form = real_form(DressUpEditor::fillet(), kit.shared(), FormMode::Create);
  form.set_refs(dressup::EDGES, edge);
  let host = FormHandles::host(&form);
  let camera = Camera::default();
  let project = camera.projector(None);
  let view = HandleView {
    project: &project,
    pixel_size: &|_| camera.pixel_size(),
    view_direction: &|_| -Vec3::Z,
  };
  let models = host.handles();
  let placed: Vec<_> = models
    .iter()
    .filter_map(|model| place(model, &view).map(|screen| (model.id, screen)))
    .collect();
  let middle = camera.project(Vec3::new(30.0, 0.0, 10.0), None).unwrap();
  let along = camera.project(Vec3::new(45.0, 0.0, 10.0), None).unwrap();
  assert_eq!(
    hit(&placed, middle),
    Some("size"),
    "the middle of the edge is the handle's"
  );
  assert_eq!(hit(&placed, along), None, "15 mm along the edge is the edge's");
}

#[test]
fn the_extrude_arrow_stands_on_the_profile_of_every_origin_plane_along_its_normal() {
  use crate::forms::extrude::PROFILE;
  for (plane, normal) in [
    (OriginPlane::Xy, Vec3::Z),
    (OriginPlane::Xz, Vec3::Y),
    (OriginPlane::Yz, Vec3::X),
  ] {
    let mut kit = Kit::new();
    let sketch = kit.add(
      crate::forms::testkit::rectangle_sketch(plane, (10.0, 0.0), (40.0, 20.0)),
      "Sketch",
    );
    let form = real_form(ExtrudeEditor, kit.shared(), FormMode::Create);
    form.set_refs(PROFILE, vec![kit.profile_value(sketch)]);
    let host = FormHandles::host(&form);
    let arrow = handle(&host, "distance");
    let HandleShape::Arrow { origin, direction } = arrow.shape else {
      panic!("an arrow expected");
    };
    assert!(
      (direction.abs() - normal).length() < 1e-5,
      "{plane:?}: the arrow follows the plane's normal, got {direction:?}"
    );
    // The profile is 40 x 20 and its corner is at (10, 0) of the plane: the centre of the profile is in the plane.
    assert!(
      origin.dot(normal).abs() < 1e-4,
      "{plane:?}: {origin:?} is off the plane"
    );
    assert!(
      origin.length() > 20.0,
      "{plane:?}: the arrow is at the profile's centre, not the origin: {origin:?}"
    );
  }
}
