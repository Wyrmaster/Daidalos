//! Tests of the T-38 feature dialogs: the form model (fields, validation, build and load round trips) and the previews
//! against the real kernel with analytic volumes, editing, undo and the failure paths.

use std::f64::consts::PI;
use std::rc::Rc;

use daidalos_model::document::{
  BodyId, Document, Extent, ExtentTarget, LoftMode, OriginAxis, OriginPlane, PathRef, PlaneRef, StepId, StepKind,
  SweepFrame,
};

use super::candidates::{axes, line_ends, paths};
use super::combine::{self, CombineEditor};
use super::editor::StepEditor;
use super::extrude::{self, ExtrudeEditor};
use super::field::{FieldValue, RefValue};
use super::loft::{self, LoftEditor};
use super::operation::{OPERATION, TARGET};
use super::preview::PreviewStatus;
use super::revolve::{self, RevolveEditor};
use super::session::{FieldStatus, FormMode, FormSession};
use super::sweep::{self, SweepEditor};
use super::testkit::*;
use crate::tools::tool::fake::FakeBackend;

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

fn near(actual: f64, expected: f64) {
  assert!(
    (actual - expected).abs() < 1e-3 * expected.abs().max(1.0),
    "{actual} != {expected}"
  );
}

fn fake(editor: impl StepEditor + 'static, document: &Document, mode: FormMode) -> Rc<FormSession> {
  FormSession::new(
    Rc::new(editor),
    document.clone().into(),
    mode,
    Rc::new(FakeBackend::default()),
  )
  .unwrap()
}

fn status(form: &FormSession, id: &str) -> FieldStatus {
  form
    .view()
    .fields
    .into_iter()
    .find(|field| field.id == id)
    .unwrap()
    .status
}

fn visible(form: &FormSession, id: &str) -> bool {
  form
    .view()
    .fields
    .into_iter()
    .find(|field| field.id == id)
    .unwrap()
    .visible
}

/// The step the form's command adds to a copy of the document.
fn made(form: &FormSession, document: &Document) -> StepKind {
  let mut copy = document.clone();
  let id = form.confirm().unwrap().run_on(&mut copy).unwrap().unwrap();
  copy.step(id).unwrap().kind.clone()
}

// ----- the shared documents -----

/// A 40 x 20 rectangle on XY at the origin (sketch only).
fn base_sketch() -> (Kit, StepId) {
  let mut kit = Kit::new();
  let sketch = kit.add(
    rectangle_sketch(OriginPlane::Xy, (0.0, 0.0), (40.0, 20.0)),
    "Base sketch",
  );
  (kit, sketch)
}

// ----- extrude: the form -----

#[test]
fn the_extent_decides_which_fields_are_shown() {
  let (kit, _) = base_sketch();
  let form = fake(ExtrudeEditor, &kit.document, FormMode::Create);
  assert!(visible(&form, extrude::DISTANCE) && visible(&form, extrude::FLIP) && visible(&form, extrude::SYMMETRIC));
  assert!(!visible(&form, extrude::TO_FACE) && !visible(&form, extrude::TO_PLANE) && !visible(&form, extrude::TO_BODY));
  form.set_choice(extrude::EXTENT, 1);
  assert!(!visible(&form, extrude::DISTANCE) && visible(&form, extrude::SYMMETRIC) && visible(&form, extrude::FLIP));
  assert!(form.view().can_confirm, "through all needs nothing more");
  for (choice, field) in [(2, extrude::TO_FACE), (3, extrude::TO_PLANE), (4, extrude::TO_BODY)] {
    form.set_choice(extrude::EXTENT, choice);
    assert!(visible(&form, field), "{field}");
    assert!(
      !visible(&form, extrude::DISTANCE) && !visible(&form, extrude::SYMMETRIC) && !visible(&form, extrude::FLIP)
    );
    assert!(matches!(status(&form, field), FieldStatus::Missing(_)), "{field}");
    assert!(!form.view().can_confirm);
  }
}

#[test]
fn the_hint_of_the_extent_follows_the_choice() {
  let (kit, _) = base_sketch();
  let form = fake(ExtrudeEditor, &kit.document, FormMode::Create);
  let hint = |form: &FormSession| {
    form
      .view()
      .fields
      .into_iter()
      .find(|field| field.id == extrude::EXTENT)
      .unwrap()
      .hint
  };
  let first = hint(&form).unwrap();
  form.set_choice(extrude::EXTENT, 1);
  assert_ne!(hint(&form).unwrap(), first);
  assert_eq!(
    form
      .view()
      .fields
      .into_iter()
      .find(|field| field.id == extrude::DISTANCE)
      .unwrap()
      .hint,
    None
  );
}

#[test]
fn every_extent_builds_and_loads_back_to_the_same_values() {
  let (mut kit, first_sketch) = base_sketch();
  let (_, step, body) = kit.block(XY, (100.0, 0.0), (5.0, 5.0), "5 mm", "Block");
  kit.offset_plane(OriginPlane::Xy, "12 mm", "Up");
  let model = rebuilt(&kit.document);
  let face = top_face(&model, body, step);
  let plane = PlaneRef::Construction {
    step: kit.document.timeline().last().unwrap().id,
  };
  let cases = [
    (0, extrude::DISTANCE, FieldValue::Text("3 mm".into())),
    (1, extrude::DISTANCE, FieldValue::Text("3 mm".into())),
    (2, extrude::TO_FACE, FieldValue::Refs(vec![RefValue::Face(face)])),
    (3, extrude::TO_PLANE, FieldValue::Refs(vec![RefValue::Plane(plane)])),
    (4, extrude::TO_BODY, FieldValue::Refs(vec![RefValue::Body(body)])),
  ];
  for (choice, field, value) in cases {
    let form = fake(ExtrudeEditor, &kit.document, FormMode::Create);
    form.set_refs(extrude::PROFILE, vec![kit.profile_value(first_sketch)]);
    form.set_choice(extrude::EXTENT, choice);
    match value {
      FieldValue::Text(text) => form.set_text(field, &text),
      FieldValue::Refs(values) => form.set_refs(field, values),
      _ => unreachable!(),
    }
    let kind = made(&form, &kit.document);
    let StepKind::Extrude(step) = &kind else {
      panic!("an extrusion");
    };
    let matches_choice = matches!(
      (choice, &step.extent),
      (0, Extent::Distance { .. })
        | (1, Extent::ThroughAll)
        | (
          2,
          Extent::ToObject {
            target: ExtentTarget::Face { .. }
          }
        )
        | (
          3,
          Extent::ToObject {
            target: ExtentTarget::Plane { .. }
          }
        )
        | (
          4,
          Extent::ToObject {
            target: ExtentTarget::Body { .. }
          }
        )
    );
    assert!(matches_choice, "{choice}: {:?}", step.extent);
    let loaded = ExtrudeEditor.load(&kind, &kit.document).unwrap();
    assert_eq!(loaded.choice(extrude::EXTENT), choice);
    assert_eq!(
      ExtrudeEditor.build(&loaded, &kit.document).unwrap(),
      kind,
      "round trip {choice}"
    );
  }
}

#[test]
fn flip_and_symmetric_are_not_stored_for_an_extent_that_ends_at_an_object() {
  let (mut kit, _) = base_sketch();
  kit.offset_plane(OriginPlane::Xy, "12 mm", "Up");
  let plane = PlaneRef::Construction {
    step: kit.document.timeline().last().unwrap().id,
  };
  let form = fake(ExtrudeEditor, &kit.document, FormMode::Create);
  form.set_bool(extrude::FLIP, true);
  form.set_bool(extrude::SYMMETRIC, true);
  form.set_choice(extrude::EXTENT, 3);
  form.set_refs(extrude::TO_PLANE, vec![RefValue::Plane(plane)]);
  let StepKind::Extrude(step) = made(&form, &kit.document) else {
    panic!("an extrusion");
  };
  assert!(!step.reverse && !step.symmetric);
}

// ----- extrude: the kernel -----

#[test]
fn the_extent_to_a_plane_a_face_and_a_body_reaches_the_object() {
  let (mut kit, sketch) = base_sketch();
  let up = kit.offset_plane(OriginPlane::Xy, "20 mm", "Up");
  let (_, step, body) = kit.block(
    PlaneRef::Construction { step: up },
    (10.0, 5.0),
    (5.0, 5.0),
    "5 mm",
    "Block",
  );
  let model = rebuilt(&kit.document);
  assert!(model.is_complete(), "{:?}", model.reports());
  let face = top_face(&model, body, step);
  let profile = kit.profile_value(sketch);
  let cases = [
    (
      3,
      extrude::TO_PLANE,
      RefValue::Plane(PlaneRef::Construction { step: up }),
      40.0 * 20.0 * 20.0,
    ),
    (2, extrude::TO_FACE, RefValue::Face(face), 40.0 * 20.0 * 25.0),
  ];
  for (choice, field, value, expected) in cases {
    let form = real_form(ExtrudeEditor, kit.shared(), FormMode::Create);
    form.set_refs(extrude::PROFILE, vec![profile.clone()]);
    form.set_choice(extrude::EXTENT, choice);
    form.set_refs(field, vec![value]);
    wait_for_preview(&form);
    let preview = form
      .preview_model()
      .unwrap_or_else(|| panic!("{:?}", form.preview_status()));
    let volumes = volumes(&preview);
    assert!(
      volumes.iter().any(|volume| (volume - expected).abs() < 1e-3),
      "{choice}: {volumes:?}"
    );
  }
  // To the body above the sketch: the extrusion stops where it first meets the body (at z 20).
  let form = real_form(ExtrudeEditor, kit.shared(), FormMode::Create);
  form.set_refs(extrude::PROFILE, vec![profile]);
  form.set_choice(extrude::EXTENT, 4);
  form.set_refs(extrude::TO_BODY, vec![RefValue::Body(body)]);
  wait_for_preview(&form);
  let preview = form
    .preview_model()
    .unwrap_or_else(|| panic!("{:?}", form.preview_status()));
  assert!(
    volumes(&preview)
      .iter()
      .any(|volume| (volume - 40.0 * 20.0 * 20.0).abs() < 1e-3)
  );
}

#[test]
fn through_all_cuts_the_whole_body_and_flip_turns_it_round() {
  let mut kit = Kit::new();
  let (_, _, body) = kit.block(XY, (0.0, 0.0), (40.0, 20.0), "10 mm", "Plate");
  let hole = kit.add(
    rectangle_sketch(OriginPlane::Xy, (10.0, 5.0), (10.0, 10.0)),
    "Hole sketch",
  );
  let form = real_form(ExtrudeEditor, kit.shared(), FormMode::Create);
  form.set_refs(extrude::PROFILE, vec![kit.profile_value(hole)]);
  form.set_choice(extrude::EXTENT, 1);
  form.set_choice(OPERATION, 2);
  form.set_refs(TARGET, vec![RefValue::Body(body)]);
  near(preview_volume(&form), 8000.0 - 1000.0);
  form.set_bool(extrude::FLIP, true);
  near(preview_volume(&form), 8000.0);
  form.set_bool(extrude::FLIP, false);
  form.set_bool(extrude::SYMMETRIC, true);
  near(preview_volume(&form), 8000.0 - 1000.0);
}

// ----- the operation, in one command -----

fn two_blocks() -> (Kit, StepId, BodyId, StepId, BodyId) {
  let mut kit = Kit::new();
  let (_, first, a) = kit.block(XY, (0.0, 0.0), (40.0, 20.0), "10 mm", "First");
  let (_, second, b) = kit.block(XY, (20.0, 0.0), (40.0, 20.0), "10 mm", "Second");
  (kit, first, a, second, b)
}

#[test]
fn an_extrusion_switches_from_a_new_body_to_join_and_back_in_one_undo_step() {
  let (kit, _, a, second, _) = two_blocks();
  let session = session_of(&kit.document);
  assert_eq!(session.document().bodies().len(), 2);
  let form = real_form(ExtrudeEditor, session.document(), FormMode::Edit(second));
  form.set_choice(OPERATION, 1);
  form.set_refs(TARGET, vec![RefValue::Body(a)]);
  near(preview_volume(&form), 12000.0);
  form.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Edit Extrude"));
  assert_eq!(session.document().bodies().len(), 1, "the body record is gone");
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 12000.0);
  let joined = session.document();
  let back = real_form(ExtrudeEditor, joined, FormMode::Edit(second));
  assert_eq!(back.values().choice(OPERATION), 1);
  back.set_choice(OPERATION, 0);
  back.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.document().bodies().len(), 2, "a body record is made again");
  wait_idle(&session);
  assert_eq!(session.model().unwrap().bodies().len(), 2);
  session.undo();
  assert_eq!(session.document().bodies().len(), 1, "one undo undoes the switch back");
  session.undo();
  assert_eq!(session.document().bodies().len(), 2, "and one more the switch to join");
}

#[test]
fn a_body_that_a_later_step_uses_cannot_be_given_up_and_the_form_says_so() {
  let (mut kit, _, a, second, b) = two_blocks();
  kit.add(
    StepKind::Combine(daidalos_model::document::CombineStep {
      target: a,
      tools: vec![b],
      operation: daidalos_model::document::BooleanOp::Join,
      keep_tools: false,
    }),
    "Combine",
  );
  let form = real_form(ExtrudeEditor, kit.shared(), FormMode::Edit(second));
  form.set_choice(OPERATION, 1);
  form.set_refs(TARGET, vec![RefValue::Body(a)]);
  let view = form.view();
  assert!(!view.can_confirm);
  assert!(
    view.problem.as_deref().is_some_and(|text| text.contains("Combine")),
    "{:?}",
    view.problem
  );
}

#[test]
fn the_picker_of_an_edited_step_offers_only_what_comes_before_it() {
  let (kit, first, a, _, b) = two_blocks();
  let form = real_form(ExtrudeEditor, kit.shared(), FormMode::Edit(first));
  form.set_choice(OPERATION, 2);
  let offered: Vec<_> = form
    .candidates(TARGET, super::field::RefKind::Body)
    .into_iter()
    .map(|(_, value)| value)
    .collect();
  assert!(
    !offered.contains(&RefValue::Body(a)) && !offered.contains(&RefValue::Body(b)),
    "{offered:?}"
  );
  let creating = real_form(ExtrudeEditor, kit.shared(), FormMode::Create);
  assert_eq!(creating.candidates(TARGET, super::field::RefKind::Body).len(), 2);
}

// ----- revolve -----

fn ring_sketch() -> (Kit, StepId) {
  let mut kit = Kit::new();
  let sketch = kit.add(
    rectangle_sketch(OriginPlane::Xy, (10.0, 0.0), (10.0, 10.0)),
    "Ring sketch",
  );
  (kit, sketch)
}

fn revolve_form(kit: &Kit, sketch: StepId, axis: RefValue) -> Rc<FormSession> {
  let form = real_form(RevolveEditor, kit.shared(), FormMode::Create);
  form.set_refs(revolve::PROFILE, vec![kit.profile_value(sketch)]);
  form.set_refs(revolve::AXIS, vec![axis]);
  form
}

fn y_axis() -> RefValue {
  RefValue::Axis(daidalos_model::document::AxisRef::Origin { axis: OriginAxis::Y })
}

#[test]
fn a_full_revolution_of_a_rectangle_has_the_volume_of_pappus_and_a_quarter_a_quarter_of_it() {
  let (kit, sketch) = ring_sketch();
  let form = revolve_form(&kit, sketch, y_axis());
  let full = 2.0 * PI * 15.0 * 100.0;
  near(preview_volume(&form), full);
  form.set_bool(revolve::FULL, false);
  form.set_text(revolve::ANGLE, "90 deg");
  near(preview_volume(&form), full / 4.0);
  form.set_text(revolve::ANGLE, "half");
  assert!(matches!(status(&form, revolve::ANGLE), FieldStatus::Error { .. }));
}

#[test]
fn the_angle_is_limited_to_a_turn_and_the_limits_are_named_in_degrees() {
  let (kit, sketch) = ring_sketch();
  let form = revolve_form(&kit, sketch, y_axis());
  form.set_bool(revolve::FULL, false);
  for text in ["0 deg", "400 deg", "-10 deg"] {
    form.set_text(revolve::ANGLE, text);
    let FieldStatus::Error { message, .. } = status(&form, revolve::ANGLE) else {
      panic!("{text} is outside the range");
    };
    assert!(message.contains("360 deg"), "{message}");
  }
  form.set_text(revolve::ANGLE, "360 deg");
  assert!(form.view().can_confirm);
  assert!(
    !visible(&revolve_form(&kit, sketch, y_axis()), revolve::ANGLE),
    "hidden for a full turn"
  );
}

#[test]
fn a_revolve_turns_about_a_sketch_line_and_loads_back() {
  let (kit, sketch) = ring_sketch();
  let left_edge = axes(&kit.document)
    .into_iter()
    .find_map(|(_, value)| match &value {
      RefValue::Axis(daidalos_model::document::AxisRef::SketchLine { sketch, entity })
        if line_ends(&kit.document, *sketch, *entity).is_some_and(|((ax, _), (bx, _))| ax == 10.0 && bx == 10.0) =>
      {
        Some(value)
      }
      _ => None,
    })
    .expect("the left edge is offered");
  let form = revolve_form(&kit, sketch, left_edge);
  near(preview_volume(&form), PI * 100.0 * 10.0);
  let kind = made(&form, &kit.document);
  let loaded = RevolveEditor.load(&kind, &kit.document).unwrap();
  assert!(loaded.flag(revolve::FULL));
  assert_eq!(RevolveEditor.build(&loaded, &kit.document).unwrap(), kind);
}

#[test]
fn an_axis_through_the_profile_is_a_kernel_error_shown_in_the_dialog() {
  let mut kit = Kit::new();
  let sketch = kit.add(
    rectangle_sketch(OriginPlane::Xy, (-20.0, 0.0), (40.0, 10.0)),
    "Across the axis",
  );
  let form = revolve_form(&kit, sketch, y_axis());
  wait_for_preview(&form);
  assert!(matches!(form.preview_status(), PreviewStatus::Failed(message) if !message.is_empty()));
  assert!(!form.view().can_confirm);
}

#[test]
fn the_revolve_form_needs_a_profile_and_an_axis() {
  let (kit, _) = ring_sketch();
  let form = fake(RevolveEditor, &kit.document, FormMode::Create);
  assert!(matches!(status(&form, revolve::AXIS), FieldStatus::Missing(text) if text.contains("axis")));
  assert!(!form.view().can_confirm);
  form.set_refs(revolve::AXIS, vec![y_axis()]);
  assert!(form.view().can_confirm, "the only profile is preselected");
}

#[test]
fn editing_a_revolve_changes_the_volume() {
  let (mut kit, sketch) = ring_sketch();
  let step = {
    let form = revolve_form(&kit, sketch, y_axis());
    let kind = made(&form, &kit.document);
    let step = kit.add(kind, "Revolve");
    kit
      .document
      .add_body(None, daidalos_model::document::BodyKind::Solid { created_by: step })
      .unwrap();
    step
  };
  let session = session_of(&kit.document);
  let form = real_form(RevolveEditor, session.document(), FormMode::Edit(step));
  form.set_bool(revolve::FULL, false);
  form.set_text(revolve::ANGLE, "180 deg");
  form.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Edit Revolve"));
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 2.0 * PI * 15.0 * 100.0 / 2.0);
  let again = real_form(RevolveEditor, session.document(), FormMode::Edit(step));
  assert!(!again.values().flag(revolve::FULL));
  assert_eq!(again.values().text(revolve::ANGLE), "180 deg");
}

// ----- sweep -----

/// A circle of radius 5 on XY and a vertical line of 40 mm on XZ.
fn pipe() -> (Kit, StepId, StepId) {
  let mut kit = Kit::new();
  let circle = kit.add(circle_sketch(OriginPlane::Xy, (0.0, 0.0), 5.0), "Circle");
  let line = kit.add(polyline_sketch(OriginPlane::Xz, &[(0.0, 0.0), (0.0, 40.0)]), "Path");
  (kit, circle, line)
}

fn sweep_form(kit: &Kit, circle: StepId, path: Option<RefValue>) -> Rc<FormSession> {
  let form = real_form(SweepEditor, kit.shared(), FormMode::Create);
  form.set_refs(sweep::PROFILE, vec![kit.profile_value(circle)]);
  if let Some(path) = path {
    form.set_refs(sweep::PATH, vec![path]);
  }
  form
}

fn only_path(kit: &Kit, sketch: StepId) -> RefValue {
  paths(&kit.document)
    .into_iter()
    .map(|(_, value)| value)
    .find(|value| matches!(value, RefValue::Path(path) if path.sketch == sketch))
    .expect("a path of the sketch")
}

#[test]
fn a_circle_swept_along_a_line_is_a_cylinder() {
  let (kit, circle, line) = pipe();
  let form = sweep_form(&kit, circle, Some(only_path(&kit, line)));
  near(preview_volume(&form), PI * 25.0 * 40.0);
  for (choice, frame) in [
    (0, SweepFrame::CorrectedFrenet),
    (1, SweepFrame::Frenet),
    (2, SweepFrame::Fixed),
  ] {
    form.set_choice(sweep::FRAME, choice);
    let StepKind::Sweep(step) = made(&form, &kit.document) else {
      panic!("a sweep");
    };
    assert_eq!(step.frame, frame);
  }
}

#[test]
fn a_sweep_loads_back_and_a_path_that_does_not_connect_fails_in_the_kernel() {
  let (mut kit, circle, line) = pipe();
  let form = sweep_form(&kit, circle, Some(only_path(&kit, line)));
  let kind = made(&form, &kit.document);
  let loaded = SweepEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(SweepEditor.build(&loaded, &kit.document).unwrap(), kind);
  // Two lines with a gap between them are two paths; joined by hand they are not a connected path.
  let split = kit.add(polyline_sketch(OriginPlane::Xz, &[(0.0, 0.0), (0.0, 10.0)]), "Gap one");
  let second = kit.add(polyline_sketch(OriginPlane::Xz, &[(0.0, 20.0), (0.0, 30.0)]), "Gap two");
  assert_ne!(split, second);
  let bad = RefValue::Path(PathRef {
    sketch: split,
    entities: vec![0, 99],
  });
  let form = sweep_form(&kit, circle, Some(bad));
  wait_for_preview(&form);
  assert!(matches!(form.preview_status(), PreviewStatus::Failed(message) if !message.is_empty()));
  assert!(!form.view().can_confirm);
}

#[test]
fn a_sweep_needs_a_profile_and_a_path() {
  let (kit, _, _) = pipe();
  let form = fake(SweepEditor, &kit.document, FormMode::Create);
  assert_eq!(
    status(&form, sweep::PROFILE),
    FieldStatus::Fine,
    "the only profile is preselected"
  );
  form.set_refs(sweep::PROFILE, Vec::new());
  assert!(matches!(status(&form, sweep::PROFILE), FieldStatus::Missing(_)));
  assert!(matches!(status(&form, sweep::PATH), FieldStatus::Missing(text) if text.contains("path")));
  assert!(!form.view().can_confirm);
}

// ----- loft -----

/// A 40 x 20 rectangle on XY and a 10 x 10 one 30 mm above it.
fn frustum() -> (Kit, StepId, StepId) {
  let mut kit = Kit::new();
  let bottom = kit.add(rectangle_sketch(OriginPlane::Xy, (0.0, 0.0), (40.0, 20.0)), "Bottom");
  let up = kit.offset_plane(OriginPlane::Xy, "30 mm", "Up");
  let top = kit.add(
    rectangle_on(PlaneRef::Construction { step: up }, (15.0, 5.0), (10.0, 10.0)),
    "Top",
  );
  (kit, bottom, top)
}

fn loft_form(kit: &Kit, sketches: &[StepId]) -> Rc<FormSession> {
  let form = real_form(LoftEditor, kit.shared(), FormMode::Create);
  form.set_refs(
    loft::PROFILES,
    sketches.iter().map(|sketch| kit.profile_value(*sketch)).collect(),
  );
  form
}

#[test]
fn a_ruled_loft_of_two_rectangles_has_the_volume_of_a_prismatoid() {
  let (kit, bottom, top) = frustum();
  let form = loft_form(&kit, &[bottom, top]);
  form.set_choice(loft::MODE, 1);
  near(
    preview_volume(&form),
    30.0 / 6.0 * (800.0 + 4.0 * (25.0 * 15.0) + 100.0),
  );
  let reversed = loft_form(&kit, &[top, bottom]);
  reversed.set_choice(loft::MODE, 1);
  near(preview_volume(&reversed), 12000.0);
  let smooth = loft_form(&kit, &[bottom, top]);
  assert!(preview_volume(&smooth) > 5000.0);
}

#[test]
fn a_loft_needs_two_profiles_and_keeps_their_order() {
  let (kit, bottom, top) = frustum();
  let form = fake(LoftEditor, &kit.document, FormMode::Create);
  assert!(matches!(status(&form, loft::PROFILES), FieldStatus::Missing(text) if text.contains("at least 2")));
  form.set_refs(loft::PROFILES, vec![kit.profile_value(bottom)]);
  assert!(matches!(status(&form, loft::PROFILES), FieldStatus::Missing(text) if text.contains("now 1")));
  assert!(!form.view().can_confirm);
  form.set_refs(loft::PROFILES, vec![kit.profile_value(top), kit.profile_value(bottom)]);
  assert!(form.view().can_confirm);
  form.set_choice(loft::MODE, 1);
  let kind = made(&form, &kit.document);
  let StepKind::Loft(step) = &kind else {
    panic!("a loft");
  };
  assert_eq!(step.profiles[0].sketch, top);
  assert_eq!(step.mode, LoftMode::Ruled);
  let loaded = LoftEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(LoftEditor.build(&loaded, &kit.document).unwrap(), kind);
}

#[test]
fn profiles_that_cannot_be_lofted_fail_in_the_kernel() {
  let mut kit = Kit::new();
  let a = kit.add(rectangle_sketch(OriginPlane::Xy, (0.0, 0.0), (40.0, 20.0)), "A");
  let b = kit.add(circle_sketch(OriginPlane::Xy, (50.0, 0.0), 5.0), "B");
  let form = loft_form(&kit, &[a, b]);
  wait_for_preview(&form);
  assert!(
    matches!(form.preview_status(), PreviewStatus::Failed(message) if !message.is_empty()),
    "{:?}",
    form.preview_status()
  );
  assert!(!form.view().can_confirm);
}

#[test]
fn a_loft_is_edited_and_its_list_reordered_into_one_undo_step() {
  let (mut kit, bottom, top) = frustum();
  let form = loft_form(&kit, &[bottom, top]);
  form.set_choice(loft::MODE, 1);
  let kind = made(&form, &kit.document);
  let step = kit.add(kind, "Loft");
  kit
    .document
    .add_body(None, daidalos_model::document::BodyKind::Solid { created_by: step })
    .unwrap();
  let session = session_of(&kit.document);
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 12000.0);
  let edit = real_form(LoftEditor, session.document(), FormMode::Edit(step));
  edit.set_choice(loft::MODE, 0);
  edit.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Edit Loft"));
  wait_idle(&session);
  assert!(session.model().unwrap().is_complete());
  session.undo();
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 12000.0);
}

// ----- combine -----

fn overlapping() -> (Kit, BodyId, BodyId) {
  let (kit, _, a, _, b) = two_blocks();
  (kit, a, b)
}

fn combine_form(kit: &Kit, target: BodyId, tools: &[BodyId], operation: usize) -> Rc<FormSession> {
  let form = real_form(CombineEditor::default(), kit.shared(), FormMode::Create);
  form.set_refs(combine::TARGET, vec![RefValue::Body(target)]);
  form.set_refs(combine::TOOLS, tools.iter().map(|body| RefValue::Body(*body)).collect());
  form.set_choice(combine::OPERATION, operation);
  form
}

#[test]
fn combine_joins_cuts_and_intersects_with_the_analytic_volumes() {
  let (kit, a, b) = overlapping();
  near(preview_volume(&combine_form(&kit, a, &[b], 0)), 12000.0);
  near(preview_volume(&combine_form(&kit, a, &[b], 1)), 4000.0);
  near(preview_volume(&combine_form(&kit, a, &[b], 2)), 4000.0);
}

#[test]
fn a_combine_preset_starts_with_its_operation_and_the_dialog_still_offers_all_three() {
  use daidalos_model::document::BooleanOp;
  let (kit, _, _) = overlapping();
  for (operation, index) in [(BooleanOp::Join, 0), (BooleanOp::Cut, 1), (BooleanOp::Intersect, 2)] {
    let form = fake(CombineEditor::new(operation), &kit.document, FormMode::Create);
    assert_eq!(form.values().choice(combine::OPERATION), index);
  }
  let form = fake(CombineEditor::default(), &kit.document, FormMode::Create);
  assert_eq!(form.values().choice(combine::OPERATION), 0);
}

#[test]
fn keeping_the_tools_keeps_their_bodies() {
  let (kit, a, b) = overlapping();
  let form = combine_form(&kit, a, &[b], 1);
  wait_for_preview(&form);
  assert_eq!(form.preview_model().unwrap().bodies().len(), 1);
  form.set_bool(combine::KEEP, true);
  wait_for_preview(&form);
  let kept = form.preview_model().unwrap();
  assert_eq!(kept.bodies().len(), 2);
  assert!(kept.bodies().contains_key(&b));
}

#[test]
fn the_target_cannot_be_a_tool_and_the_pickers_leave_each_other_out() {
  let (kit, a, b) = overlapping();
  let form = fake(CombineEditor::default(), &kit.document, FormMode::Create);
  assert!(matches!(status(&form, combine::TARGET), FieldStatus::Missing(_)));
  assert!(matches!(status(&form, combine::TOOLS), FieldStatus::Missing(_)));
  form.set_refs(combine::TARGET, vec![RefValue::Body(a)]);
  form.set_refs(combine::TOOLS, vec![RefValue::Body(a)]);
  assert!(matches!(status(&form, combine::TOOLS), FieldStatus::Error { message, .. } if message.contains("target")));
  assert!(!form.view().can_confirm);
  form.set_refs(combine::TOOLS, vec![RefValue::Body(b)]);
  assert!(form.view().can_confirm);
  let tools: Vec<_> = form
    .candidates(combine::TOOLS, super::field::RefKind::Body)
    .into_iter()
    .map(|(_, value)| value)
    .collect();
  assert_eq!(tools, vec![RefValue::Body(b)]);
  let targets: Vec<_> = form
    .candidates(combine::TARGET, super::field::RefKind::Body)
    .into_iter()
    .map(|(_, value)| value)
    .collect();
  assert_eq!(targets, vec![RefValue::Body(a)]);
}

#[test]
fn a_combine_commits_one_undo_step_loads_back_and_a_miss_is_an_error() {
  let (kit, a, b) = overlapping();
  let session = session_of(&kit.document);
  let form = real_form(CombineEditor::default(), session.document(), FormMode::Create);
  form.set_refs(combine::TARGET, vec![RefValue::Body(a)]);
  form.set_refs(combine::TOOLS, vec![RefValue::Body(b)]);
  form.set_choice(combine::OPERATION, 1);
  form.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Combine"));
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 4000.0);
  let step = session.document().timeline().last().unwrap().id;
  let edit = real_form(CombineEditor::default(), session.document(), FormMode::Edit(step));
  assert_eq!(edit.values().choice(combine::OPERATION), 1);
  edit.set_choice(combine::OPERATION, 0);
  edit.confirm().unwrap().execute(&session).unwrap();
  wait_idle(&session);
  near(volumes(&session.model().unwrap())[0], 12000.0);
  session.undo();
  session.undo();
  assert!(
    session
      .document()
      .timeline()
      .iter()
      .all(|step| !matches!(step.kind, StepKind::Combine(_)))
  );
  // Two bodies that do not touch have no common part.
  let mut apart = Kit::new();
  let (_, _, left) = apart.block(XY, (0.0, 0.0), (10.0, 10.0), "5 mm", "Left");
  let (_, _, right) = apart.block(XY, (50.0, 0.0), (10.0, 10.0), "5 mm", "Right");
  let miss = combine_form(&apart, left, &[right], 2);
  wait_for_preview(&miss);
  assert!(
    matches!(miss.preview_status(), PreviewStatus::Failed(_)),
    "{:?}",
    miss.preview_status()
  );
}

// ----- the framework -----

#[test]
fn a_problem_of_a_field_is_shown_on_that_field_and_a_general_one_on_the_form() {
  let (kit, a, _) = overlapping();
  let form = fake(CombineEditor::default(), &kit.document, FormMode::Create);
  form.set_refs(combine::TARGET, vec![RefValue::Body(a)]);
  form.set_refs(combine::TOOLS, vec![RefValue::Body(a)]);
  let view = form.view();
  assert!(view.problem.is_none(), "the problem is on the field: {view:?}");
  assert!(matches!(status(&form, combine::TOOLS), FieldStatus::Error { .. }));
}

#[test]
fn select_mode_of_a_face_field_hides_the_preview_until_it_ends() {
  let (kit, _) = base_sketch();
  let form = fake(ExtrudeEditor, &kit.document, FormMode::Create);
  assert!(!form.is_picking());
  let heard = Rc::new(std::cell::Cell::new(0));
  let counter = Rc::clone(&heard);
  form.connect(move || counter.set(counter.get() + 1));
  form.set_picking(true);
  form.set_picking(true);
  assert!(form.is_picking());
  assert_eq!(heard.get(), 1, "observers hear a change only once");
  form.set_picking(false);
  assert!(!form.is_picking());
}

#[test]
fn the_origin_planes_and_axes_are_references_without_a_step() {
  let (kit, _) = base_sketch();
  let form = fake(ExtrudeEditor, &kit.document, FormMode::Create);
  let planes = form.candidates(extrude::TO_PLANE, super::field::RefKind::Plane);
  assert_eq!(planes.len(), 3);
  assert_eq!(
    planes[1].1,
    RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xz })
  );
  assert_eq!(planes[1].1.label(&kit.document), "XZ plane");
}

#[test]
fn an_edited_step_only_takes_references_that_come_before_it() {
  let (kit, first, a, second, b) = two_blocks();
  let editing = real_form(ExtrudeEditor, kit.shared(), FormMode::Edit(first));
  assert!(!editing.is_available(&RefValue::Body(b)), "made by a later step");
  assert!(!editing.is_available(&RefValue::Body(a)), "made by the step itself");
  assert!(editing.is_available(&RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xy })));
  let later = real_form(ExtrudeEditor, kit.shared(), FormMode::Edit(second));
  assert!(later.is_available(&RefValue::Body(a)));
  assert!(!later.is_available(&RefValue::Body(b)));
  let creating = real_form(ExtrudeEditor, kit.shared(), FormMode::Create);
  assert!(creating.is_available(&RefValue::Body(a)) && creating.is_available(&RefValue::Body(b)));
}

#[test]
fn a_body_that_an_earlier_combine_used_up_is_not_offered_unless_its_tools_were_kept() {
  let (mut kit, _, a, _, b) = two_blocks();
  let combine_step = |keep_tools| {
    StepKind::Combine(daidalos_model::document::CombineStep {
      target: a,
      tools: vec![b],
      operation: daidalos_model::document::BooleanOp::Join,
      keep_tools,
    })
  };
  let step = kit.add(combine_step(false), "Combine");
  let creating = real_form(CombineEditor::default(), kit.shared(), FormMode::Create);
  let offered: Vec<_> = creating
    .candidates(combine::TARGET, super::field::RefKind::Body)
    .into_iter()
    .map(|(_, value)| value)
    .collect();
  assert_eq!(offered, vec![RefValue::Body(a)], "the used-up tool is gone");
  let editing = real_form(CombineEditor::default(), kit.shared(), FormMode::Edit(step));
  assert!(
    editing.is_available(&RefValue::Body(b)),
    "the combine itself can keep using its own tools"
  );
  let mut kept = Kit::new();
  kept.document = kit.document.clone();
  kept
    .document
    .edit_step(step, |found| found.kind = combine_step(true))
    .unwrap();
  let creating = real_form(CombineEditor::default(), kept.shared(), FormMode::Create);
  assert_eq!(
    creating.candidates(combine::TARGET, super::field::RefKind::Body).len(),
    2
  );
}
