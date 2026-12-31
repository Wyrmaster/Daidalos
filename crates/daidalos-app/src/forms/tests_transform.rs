//! Tests of the T-39 dialogs that repeat, move and scale bodies (mirror, pattern, move/copy, scale) and of the construction
//! plane and axis dialogs: form models, previews on the real kernel with analytic volumes and bounds, undo, edit and failure.

use std::rc::Rc;
use std::sync::Arc;

use daidalos_kernel::Kernel;
use daidalos_model::document::{
  AxisDefinition, AxisRef, BodyId, Document, Expression, MoveStep, OriginAxis, OriginPlane, PathRef, PatternKind,
  PlaneRef, StepId, StepKind, StepState,
};
use daidalos_model::rebuild::Model;

use super::candidates;
use super::construct::{self, AxisEditor, PlaneEditor};
use super::editor::StepEditor;
use super::field::{FieldValue, FormValues, RefKind, RefValue};
use super::mirror::{self, MirrorEditor};
use super::pattern::{self, PatternEditor};
use super::preview::PreviewStatus;
use super::session::{FieldStatus, FormMode, FormSession};
use super::testkit::*;
use super::transform::{self, MoveEditor, ScaleEditor};
use crate::session::Session;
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

fn hint(form: &FormSession, id: &str) -> Option<String> {
  form
    .view()
    .fields
    .into_iter()
    .find(|field| field.id == id)
    .and_then(|field| field.hint)
}

fn made(form: &FormSession, document: &Document) -> StepKind {
  let mut copy = document.clone();
  let id = form.confirm().unwrap().run_on(&mut copy).unwrap().unwrap();
  copy.step(id).unwrap().kind.clone()
}

fn axis(axis: OriginAxis) -> RefValue {
  RefValue::Axis(AxisRef::Origin { axis })
}

fn bounds(model: &Model, body: BodyId) -> ([f64; 3], [f64; 3]) {
  let kernel = Kernel::lock();
  let found = model.measure(&kernel, body).unwrap().bounds;
  (found.min, found.max)
}

fn assert_bounds(model: &Model, body: BodyId, min: [f64; 3], max: [f64; 3]) {
  let (low, high) = bounds(model, body);
  for axis in 0..3 {
    assert!((low[axis] - min[axis]).abs() < 1e-6, "min {low:?} != {min:?}");
    assert!((high[axis] - max[axis]).abs() < 1e-6, "max {high:?} != {max:?}");
  }
}

/// The only body of the form's preview and its model.
fn preview_of(form: &FormSession) -> Arc<Model> {
  wait_for_preview(form);
  form
    .preview_model()
    .unwrap_or_else(|| panic!("a preview, got {:?}", form.preview_status()))
}

fn only_body(model: &Model) -> BodyId {
  *model.bodies().keys().next().expect("a body")
}

// ----- mirror -----

/// A 40 x 20 x 10 block from x = 10 to 50, so its mirror image about the YZ plane does not touch it.
fn offset_block() -> (Kit, StepId, BodyId) {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  (kit, step, body)
}

fn yz() -> RefValue {
  RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Yz })
}

#[test]
fn a_mirrored_body_is_twice_the_volume_and_symmetric() {
  let (kit, _, body) = offset_block();
  let form = real_form(MirrorEditor, kit.shared(), FormMode::Create);
  form.set_refs(mirror::BODIES, vec![RefValue::Body(body)]);
  form.set_refs(mirror::PLANE, vec![yz()]);
  let model = preview_of(&form);
  near(volume(&model, only_body(&model)), 16000.0);
  assert_bounds(&model, only_body(&model), [-50.0, 0.0, 0.0], [50.0, 20.0, 10.0]);
}

#[test]
fn a_mirror_needs_something_to_mirror_and_a_plane_and_loads_back() {
  let (kit, _, body) = offset_block();
  let form = fake(MirrorEditor, &kit.document, FormMode::Create);
  assert!(!form.view().can_confirm);
  form.set_refs(mirror::PLANE, vec![yz()]);
  assert!(!form.view().can_confirm);
  assert!(
    matches!(status(&form, mirror::BODIES), FieldStatus::Error { message, .. } if message.contains("bodies or features"))
  );
  form.set_refs(mirror::BODIES, vec![RefValue::Body(body)]);
  assert!(form.view().can_confirm);
  let kind = made(&form, &kit.document);
  let loaded = MirrorEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(MirrorEditor.build(&loaded, &kit.document).unwrap(), kind);
}

#[test]
fn only_joins_and_cuts_are_offered_as_features_to_repeat() {
  let (mut kit, _, body) = offset_block();
  let sketch = kit.add(circle_sketch(OriginPlane::Xy, (30.0, 10.0), 3.0), "Hole sketch");
  let cut = kit.add(
    extrude_kind(
      kit.profile(sketch),
      "10 mm",
      daidalos_model::document::Operation::Cut { target: body },
    ),
    "Cut",
  );
  let form = fake(MirrorEditor, &kit.document, FormMode::Create);
  let features = form.candidates(mirror::FEATURES, RefKind::Feature);
  assert_eq!(features, vec![("Cut".to_string(), RefValue::Feature(cut))]);
  form.set_refs(mirror::FEATURES, vec![RefValue::Feature(cut)]);
  form.set_refs(mirror::PLANE, vec![yz()]);
  assert!(form.view().can_confirm, "a feature alone is enough");
  let real = real_form(MirrorEditor, kit.shared(), FormMode::Create);
  real.set_refs(mirror::FEATURES, vec![RefValue::Feature(cut)]);
  real.set_refs(mirror::PLANE, vec![yz()]);
  let model = preview_of(&real);
  // Two cylinders of radius 3 and height 10 on both sides... the mirrored one cuts nothing: the body ends at x = 10.
  near(volume(&model, body), 8000.0 - std::f64::consts::PI * 9.0 * 10.0);
}

#[test]
fn a_mirror_plane_that_does_not_exist_is_an_error_in_the_form() {
  let (kit, _, body) = offset_block();
  let form = real_form(MirrorEditor, kit.shared(), FormMode::Create);
  form.set_refs(mirror::BODIES, vec![RefValue::Body(body)]);
  form.set_refs(
    mirror::PLANE,
    vec![RefValue::Plane(PlaneRef::Construction { step: StepId(999) })],
  );
  let view = form.view();
  assert!(!view.can_confirm, "{view:?}");
  assert!(view.problem.is_some(), "the document refuses the step: {view:?}");
  assert!(
    form
      .confirm()
      .and_then(|command| command.run_on(&mut kit.document.clone()).map_err(|error| error.0))
      .is_err()
  );
}

// ----- pattern -----

/// A 10 x 10 x 5 block at the origin.
fn small_block() -> (Kit, StepId, BodyId) {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (0.0, 0.0), (10.0, 10.0), "5 mm", "Block");
  (kit, step, body)
}

fn pattern_form(kit: &Kit, body: BodyId) -> Rc<FormSession> {
  let form = real_form(PatternEditor, kit.shared(), FormMode::Create);
  form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
  form
}

#[test]
fn a_rectangular_pattern_of_three_by_two_boxes_is_six_times_the_volume() {
  let (kit, _, body) = small_block();
  let form = pattern_form(&kit, body);
  form.set_refs(pattern::DIRECTION_A, vec![axis(OriginAxis::X)]);
  form.set_text(pattern::COUNT_A, "3");
  form.set_text(pattern::SPACING_A, "15 mm");
  form.set_bool(pattern::SECOND, true);
  form.set_refs(pattern::DIRECTION_B, vec![axis(OriginAxis::Y)]);
  form.set_text(pattern::COUNT_B, "2");
  form.set_text(pattern::SPACING_B, "15 mm");
  let model = preview_of(&form);
  near(volume(&model, body), 6.0 * 500.0);
  assert_bounds(&model, body, [0.0, 0.0, 0.0], [40.0, 25.0, 5.0]);
}

#[test]
fn a_circular_pattern_spreads_the_copies_over_the_circle_or_an_angle() {
  let mut kit = Kit::new();
  let (_, _, body) = kit.block(XY, (20.0, -2.5), (5.0, 5.0), "5 mm", "Block");
  let form = pattern_form(&kit, body);
  form.set_choice(pattern::KIND, 1);
  form.set_refs(pattern::AXIS, vec![axis(OriginAxis::Z)]);
  form.set_text(pattern::COUNT, "4");
  let model = preview_of(&form);
  near(volume(&model, body), 4.0 * 125.0);
  assert_bounds(&model, body, [-25.0, -25.0, 0.0], [25.0, 25.0, 5.0]);
  form.set_bool(pattern::FULL, false);
  form.set_text(pattern::ANGLE, "90 deg");
  let quarter = preview_of(&form);
  assert_bounds(&quarter, body, [-2.5, -2.5, 0.0], [25.0, 25.0, 5.0]);
  // As an angle between the copies, 30 degrees x 3 gaps is the same 90 degrees.
  form.set_choice(pattern::ANGLE_MODE, 1);
  form.set_text(pattern::ANGLE, "30 deg");
  let stepped = preview_of(&form);
  assert_bounds(&stepped, body, [-2.5, -2.5, 0.0], [25.0, 25.0, 5.0]);
  near(volume(&stepped, body), 4.0 * 125.0);
}

#[test]
fn a_pattern_along_a_path_puts_a_copy_at_each_point() {
  let (mut kit, _, body) = small_block();
  kit.add(
    polyline_sketch(OriginPlane::Xy, &[(0.0, 20.0), (30.0, 20.0)]),
    "Path sketch",
  );
  let form = pattern_form(&kit, body);
  form.set_choice(pattern::KIND, 2);
  let offered = form.candidates(pattern::PATH, RefKind::Path);
  let path = offered
    .iter()
    .find(|(label, _)| label.starts_with("Path sketch"))
    .expect("the path is offered");
  form.set_refs(pattern::PATH, vec![path.1.clone()]);
  form.set_text(pattern::COUNT, "4");
  let model = preview_of(&form);
  near(volume(&model, body), 4.0 * 500.0);
  assert_bounds(&model, body, [0.0, 0.0, 0.0], [40.0, 10.0, 5.0]);
  form.set_bool(pattern::WHOLE_PATH, false);
  form.set_text(pattern::DISTANCE, "15 mm");
  let short = preview_of(&form);
  assert_bounds(&short, body, [0.0, 0.0, 0.0], [25.0, 10.0, 5.0]);
  let kind = made(&form, &kit.document);
  assert!(matches!(
    &kind,
    StepKind::Pattern(step) if matches!(&step.pattern, PatternKind::AlongPath { path: PathRef { .. }, distance: Some(_), .. })
  ));
  let loaded = PatternEditor.load(&kind, &kit.document).unwrap();
  assert!(!loaded.flag(pattern::WHOLE_PATH));
  assert_eq!(PatternEditor.build(&loaded, &kit.document).unwrap(), kind);
}

#[test]
fn the_fields_of_a_pattern_follow_its_kind() {
  let (kit, _, body) = small_block();
  let form = fake(PatternEditor, &kit.document, FormMode::Create);
  assert!(visible(&form, pattern::DIRECTION_A) && !visible(&form, pattern::DIRECTION_B));
  assert!(!visible(&form, pattern::AXIS) && !visible(&form, pattern::PATH) && !visible(&form, pattern::COUNT));
  form.set_bool(pattern::SECOND, true);
  assert!(
    visible(&form, pattern::DIRECTION_B) && visible(&form, pattern::COUNT_B) && visible(&form, pattern::SPACING_B)
  );
  form.set_choice(pattern::KIND, 1);
  assert!(visible(&form, pattern::AXIS) && visible(&form, pattern::COUNT) && !visible(&form, pattern::DIRECTION_A));
  assert!(!visible(&form, pattern::ANGLE), "a full circle needs no angle");
  form.set_bool(pattern::FULL, false);
  assert!(visible(&form, pattern::ANGLE) && visible(&form, pattern::ANGLE_MODE));
  form.set_choice(pattern::KIND, 2);
  assert!(visible(&form, pattern::PATH) && visible(&form, pattern::WHOLE_PATH) && !visible(&form, pattern::DISTANCE));
  form.set_bool(pattern::WHOLE_PATH, false);
  assert!(visible(&form, pattern::DISTANCE));
  assert!(!form.view().can_confirm);
  form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
  assert!(matches!(status(&form, pattern::PATH), FieldStatus::Missing(_)));
}

#[test]
fn a_count_above_the_limit_is_named_under_the_field_and_a_fraction_is_an_error() {
  let (kit, _, body) = small_block();
  let form = fake(PatternEditor, &kit.document, FormMode::Create);
  form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
  form.set_refs(pattern::DIRECTION_A, vec![axis(OriginAxis::X)]);
  assert_eq!(hint(&form, pattern::COUNT_A), None);
  form.set_text(pattern::COUNT_A, "2000");
  let message = hint(&form, pattern::COUNT_A).unwrap();
  assert!(message.contains("1000"), "{message}");
  assert!(form.view().can_confirm, "the pattern is limited, not refused");
  form.set_text(pattern::COUNT_A, "2.5");
  assert!(status(&form, pattern::COUNT_A).is_problem());
  form.set_text(pattern::COUNT_A, "0");
  assert!(status(&form, pattern::COUNT_A).is_problem());
}

#[test]
fn a_circular_pattern_loads_back_with_a_full_turn_and_an_explicit_angle() {
  let (kit, _, body) = small_block();
  for angle in [None, Some("120 deg")] {
    let form = fake(PatternEditor, &kit.document, FormMode::Create);
    form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
    form.set_choice(pattern::KIND, 1);
    form.set_refs(pattern::AXIS, vec![axis(OriginAxis::Z)]);
    if let Some(angle) = angle {
      form.set_bool(pattern::FULL, false);
      form.set_text(pattern::ANGLE, angle);
    }
    let kind = made(&form, &kit.document);
    let loaded = PatternEditor.load(&kind, &kit.document).unwrap();
    assert_eq!(loaded.flag(pattern::FULL), angle.is_none());
    assert_eq!(PatternEditor.build(&loaded, &kit.document).unwrap(), kind);
  }
}

// ----- move and copy -----

fn move_form(kit: &Kit, body: BodyId) -> Rc<FormSession> {
  let form = real_form(MoveEditor, kit.shared(), FormMode::Create);
  form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
  form
}

#[test]
fn moving_a_body_keeps_its_volume_and_shifts_its_bounds_and_rotation_comes_first() {
  let (kit, _, body) = small_block();
  let form = move_form(&kit, body);
  form.set_text(transform::X, "30 mm");
  form.set_text(transform::Z, "2 mm");
  let model = preview_of(&form);
  near(volume(&model, body), 500.0);
  assert_bounds(&model, body, [30.0, 0.0, 2.0], [40.0, 10.0, 7.0]);
  form.set_bool(transform::ROTATE, true);
  form.set_refs(transform::AXIS, vec![axis(OriginAxis::Z)]);
  form.set_text(transform::ANGLE, "90 deg");
  let turned = preview_of(&form);
  // Turned a quarter about Z, the block lies in x -10..0, then it moves by 30 along x.
  assert_bounds(&turned, body, [20.0, 0.0, 2.0], [30.0, 10.0, 7.0]);
}

#[test]
fn a_hand_edited_move_listing_a_body_twice_makes_one_copy_record() {
  let (kit, _, body) = small_block();
  let mut document = kit.document.clone();
  let kind = |copy| {
    StepKind::Move(MoveStep {
      bodies: vec![body, body],
      translation: [
        Expression::new("20 mm").unwrap(),
        Expression::new("0").unwrap(),
        Expression::new("0").unwrap(),
      ],
      rotation: None,
      copy,
    })
  };
  let before = document.bodies().len();
  let id = MoveEditor.add(&mut document, kind(true)).unwrap();
  assert_eq!(document.bodies().len(), before + 1, "one record for the one copy");
  assert_eq!(document.bodies_created_by(id).len(), 1);
  MoveEditor.replace(&mut document, id, kind(false)).unwrap();
  assert_eq!(document.bodies().len(), before, "nothing orphaned");
  MoveEditor.replace(&mut document, id, kind(true)).unwrap();
  assert_eq!(document.bodies_created_by(id).len(), 1);
}

#[test]
fn a_copy_makes_a_body_per_copied_body_and_keeps_the_original() {
  let (kit, _, body) = small_block();
  let session = session_of(&kit.document);
  let form = real_form(MoveEditor, session.document(), FormMode::Create);
  form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
  form.set_text(transform::X, "20 mm");
  form.set_bool(transform::COPY, true);
  let preview = preview_of(&form);
  assert_eq!(preview.bodies().len(), 2);
  form.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.undo_label().as_deref(), Some("Move"));
  assert_eq!(session.document().bodies().len(), 2, "one body record per copy");
  wait_idle(&session);
  let model = session.model().unwrap();
  assert!(model.is_complete());
  assert_bounds(&model, body, [0.0, 0.0, 0.0], [10.0, 10.0, 5.0]);
  let copy = *model.bodies().keys().find(|id| **id != body).unwrap();
  assert_bounds(&model, copy, [20.0, 0.0, 0.0], [30.0, 10.0, 5.0]);
  // Editing the copy switch off removes the record again, in one undo step.
  let step = session.document().timeline().last().unwrap().id;
  let edit = real_form(MoveEditor, session.document(), FormMode::Edit(step));
  assert!(edit.values().flag(transform::COPY));
  edit.set_bool(transform::COPY, false);
  edit.confirm().unwrap().execute(&session).unwrap();
  assert_eq!(session.document().bodies().len(), 1);
  wait_idle(&session);
  assert_bounds(&session.model().unwrap(), body, [20.0, 0.0, 0.0], [30.0, 10.0, 5.0]);
  session.undo();
  assert_eq!(session.document().bodies().len(), 2);
  session.undo();
  assert_eq!(session.document().bodies().len(), 1);
}

#[test]
fn a_move_loads_back_and_the_rotation_fields_follow_the_switch() {
  let (kit, _, body) = small_block();
  let form = fake(MoveEditor, &kit.document, FormMode::Create);
  assert!(!visible(&form, transform::AXIS) && !visible(&form, transform::ANGLE));
  form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
  form.set_bool(transform::ROTATE, true);
  assert!(matches!(status(&form, transform::AXIS), FieldStatus::Missing(_)));
  form.set_refs(transform::AXIS, vec![axis(OriginAxis::Y)]);
  form.set_text(transform::X, "width");
  assert!(status(&form, transform::X).is_problem(), "an unknown name is an error");
  form.set_text(transform::X, "5 mm");
  let kind = made(&form, &kit.document);
  let loaded = MoveEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(MoveEditor.build(&loaded, &kit.document).unwrap(), kind);
  assert!(hint(&form, transform::COPY).unwrap().contains("nothing is added"));
}

// ----- scale -----

#[test]
fn scaling_by_two_multiplies_the_volume_by_eight_and_the_bounds_by_two() {
  let (kit, _, body) = small_block();
  let form = real_form(ScaleEditor, kit.shared(), FormMode::Create);
  form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
  let model = preview_of(&form);
  near(volume(&model, body), 8.0 * 500.0);
  // the default keeps the centre of the block where it is
  assert_bounds(&model, body, [-5.0, -5.0, -2.5], [15.0, 15.0, 7.5]);
  form.set_text(transform::FACTOR, "0.5");
  near(volume(&preview_of(&form), body), 500.0 / 8.0);
  for text in ["0", "-1", "2000", "two"] {
    form.set_text(transform::FACTOR, text);
    assert!(status(&form, transform::FACTOR).is_problem(), "{text}");
  }
  let kind = made(&real_form_with(&kit, body, "1.5"), &kit.document);
  let loaded = ScaleEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(ScaleEditor.build(&loaded, &kit.document).unwrap(), kind);
}

fn factors(x: &str, y: &str, z: &str) -> FormValues {
  let mut values = FormValues::default();
  for (id, text) in [
    (transform::FACTOR_X, x),
    (transform::FACTOR_Y, y),
    (transform::FACTOR_Z, z),
  ] {
    values.set(id, FieldValue::Text(text.to_string()));
  }
  values
}

#[test]
fn factors_that_do_not_evaluate_are_compared_by_their_text() {
  let document = Document::new();
  let differ = |x, y, z| ScaleEditor::factors_differ(&factors(x, y, z), &document);
  assert!(!differ("2", "1+1", "2.0"), "equal values are the same factor");
  assert!(differ("2", "3", "2"));
  assert!(!differ("a", "a", " a "), "the same text, trimmed, is the same factor");
  assert!(differ("a", "b", "a"), "different text differs");
  assert!(
    differ("a", "2", "2"),
    "one factor that does not evaluate falls back to the text"
  );
  assert!(!differ("", "", ""));
}

/// A scale form for the block with "Scale about" set to `about`, factor 2.
fn scale_about(kit: &Kit, body: BodyId, about: usize) -> Rc<FormSession> {
  let form = real_form(ScaleEditor, kit.shared(), FormMode::Create);
  form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
  form.set_choice(transform::ABOUT, about);
  form
}

#[test]
fn each_scale_about_choice_keeps_its_point_fixed() {
  let (kit, step, body) = small_block();
  // the coordinate origin
  let form = scale_about(&kit, body, 1);
  assert_bounds(&preview_of(&form), body, [0.0; 3], [20.0, 20.0, 10.0]);
  // a point
  let form = scale_about(&kit, body, 3);
  form.set_refs(transform::CENTRE_POINT, vec![RefValue::Point([10.0, 0.0, 5.0])]);
  assert_bounds(&preview_of(&form), body, [-10.0, 0.0, -5.0], [10.0, 20.0, 5.0]);
  let kind = made(&form, &kit.document);
  let loaded = ScaleEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(ScaleEditor.build(&loaded, &kit.document).unwrap(), kind);
  // the centre of the top face (5, 5, 5)
  let form = scale_about(&kit, body, 2);
  let face = top_face(&rebuilt(&kit.document), body, step);
  form.set_refs(transform::CENTRE_FACE, vec![RefValue::Face(face)]);
  assert_bounds(&preview_of(&form), body, [-5.0, -5.0, -5.0], [15.0, 15.0, 5.0]);
  let kind = made(&form, &kit.document);
  let loaded = ScaleEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(ScaleEditor.build(&loaded, &kit.document).unwrap(), kind);
  // and the body centre, with the marker of the fixed point in the viewport
  let form = scale_about(&kit, body, 0);
  preview_of(&form);
  // the marker is left out while the kernel is busy (other tests use it too), so ask again
  let shown = (0..6000).any(|_| {
    let shown = !form.overlay().is_empty();
    if !shown {
      std::thread::sleep(std::time::Duration::from_millis(5));
    }
    shown
  });
  assert!(shown);
}

#[test]
fn the_pick_fields_follow_the_scale_about_choice_and_need_a_pick() {
  let (kit, _, body) = small_block();
  let form = scale_about(&kit, body, 0);
  assert!(!visible(&form, transform::CENTRE_FACE) && !visible(&form, transform::CENTRE_POINT));
  form.set_choice(transform::ABOUT, 2);
  assert!(visible(&form, transform::CENTRE_FACE) && !visible(&form, transform::CENTRE_POINT));
  assert!(!form.view().can_confirm);
  form.set_choice(transform::ABOUT, 3);
  assert!(!visible(&form, transform::CENTRE_FACE) && visible(&form, transform::CENTRE_POINT));
  assert!(!form.view().can_confirm);
  form.set_refs(transform::CENTRE_POINT, vec![RefValue::Point([1.0, 2.0, 3.0])]);
  assert!(form.view().can_confirm);
  assert_eq!(form.candidates(transform::CENTRE_POINT, RefKind::Point).len(), 1);
}

#[test]
fn a_uniform_switch_gives_three_factors_and_the_hint_about_approximated_surfaces() {
  let (kit, _, body) = small_block();
  let form = scale_about(&kit, body, 0);
  assert!(visible(&form, transform::FACTOR));
  assert!(
    ![transform::FACTOR_X, transform::FACTOR_Y, transform::FACTOR_Z]
      .iter()
      .any(|id| visible(&form, id))
  );
  form.set_bool(transform::UNIFORM, false);
  assert!(!visible(&form, transform::FACTOR));
  assert!(visible(&form, transform::FACTOR_X) && visible(&form, transform::FACTOR_Z));
  assert!(
    !hint(&form, transform::UNIFORM)
      .unwrap_or_default()
      .contains("approximated")
  );
  form.set_text(transform::FACTOR_X, "2");
  form.set_text(transform::FACTOR_Z, "0.5");
  assert!(hint(&form, transform::UNIFORM).unwrap().contains("approximated"));
  assert_bounds(&preview_of(&form), body, [-5.0, 0.0, 1.25], [15.0, 10.0, 3.75]);
  for text in ["0", "-1", "2000", "x"] {
    form.set_text(transform::FACTOR_Y, text);
    assert!(status(&form, transform::FACTOR_Y).is_problem(), "{text}");
  }
  form.set_text(transform::FACTOR_Y, "1");
  let kind = made(&form, &kit.document);
  let StepKind::Scale(step) = &kind else {
    panic!("a scale")
  };
  assert_eq!(step.factors.as_ref().unwrap()[2].as_str(), "0.5");
  let loaded = ScaleEditor.load(&kind, &kit.document).unwrap();
  assert!(!loaded.flag(transform::UNIFORM));
  assert_eq!(ScaleEditor.build(&loaded, &kit.document).unwrap(), kind);
}

#[test]
fn an_old_scale_step_opens_as_the_coordinate_origin() {
  let (kit, _, body) = small_block();
  let old = StepKind::Scale(daidalos_model::document::ScaleStep {
    bodies: vec![body],
    factor: daidalos_model::document::Expression::new("3").unwrap(),
    centre: daidalos_model::document::ScaleCentre::Origin,
    factors: None,
  });
  let loaded = ScaleEditor.load(&old, &kit.document).unwrap();
  assert_eq!(loaded.choice(transform::ABOUT), 1);
  assert_eq!(ScaleEditor.build(&loaded, &kit.document).unwrap(), old);
}

fn real_form_with(kit: &Kit, body: BodyId, factor: &str) -> Rc<FormSession> {
  let form = fake(ScaleEditor, &kit.document, FormMode::Create);
  form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
  form.set_text(transform::FACTOR, factor);
  form
}

#[test]
fn move_and_scale_need_bodies() {
  let (kit, ..) = small_block();
  for editor in [Rc::new(MoveEditor) as Rc<dyn StepEditor>, Rc::new(ScaleEditor)] {
    let form = FormSession::new(editor, kit.shared(), FormMode::Create, Rc::new(FakeBackend::default())).unwrap();
    assert!(matches!(status(&form, transform::BODIES), FieldStatus::Missing(_)) || !form.view().can_confirm);
    assert!(!form.view().can_confirm);
  }
}

// ----- construction geometry -----

/// Commits a plane form in a session and returns the id of the step.
fn commit_plane(session: &Rc<Session>, form: &FormSession) -> StepId {
  form.confirm().unwrap().execute(session).unwrap();
  wait_idle(session);
  session.document().timeline().last().unwrap().id
}

#[test]
fn an_offset_plane_is_a_sketch_plane_for_a_block_that_starts_there() {
  let (kit, ..) = small_block();
  let session = session_of(&kit.document);
  let form = real_form(PlaneEditor, session.document(), FormMode::Create);
  form.set_refs(construct::BASE, vec![RefValue::Plane(XY)]);
  form.set_text(construct::DISTANCE, "12 mm");
  let plane = commit_plane(&session, &form);
  assert_eq!(session.undo_label().as_deref(), Some("Plane"));
  assert!(
    candidates::planes(&session.document())
      .iter()
      .any(|(_, value)| *value == RefValue::Plane(PlaneRef::Construction { step: plane })),
    "the plane is offered as a sketch and reference plane"
  );
  let mut document = Document::clone(&session.document());
  let mut kit = Kit {
    document: document.clone(),
  };
  let (_, _, body) = kit.block(
    PlaneRef::Construction { step: plane },
    (0.0, 0.0),
    (10.0, 10.0),
    "10 mm",
    "Up",
  );
  document = kit.document;
  let model = rebuilt(&document);
  assert!(model.is_complete());
  assert_bounds(&model, body, [0.0, 0.0, 12.0], [10.0, 10.0, 22.0]);
  assert!(model.plane_of(plane).is_some());
}

#[test]
fn an_angled_plane_and_a_plane_through_three_points_are_built_and_load_back() {
  let (kit, ..) = small_block();
  let angled = real_form(PlaneEditor, kit.shared(), FormMode::Create);
  angled.set_choice(construct::TYPE, 1);
  angled.set_refs(construct::BASE, vec![RefValue::Plane(XY)]);
  angled.set_refs(construct::AXIS, vec![axis(OriginAxis::X)]);
  angled.set_text(construct::ANGLE, "90 deg");
  let model = preview_of(&angled);
  let step = model.document().timeline().last().unwrap().id;
  let plane = model.plane_of(step).unwrap();
  assert!(plane.normal[0].abs() < 1e-9 && plane.normal[1].abs() > 0.999 && plane.normal[2].abs() < 1e-9);
  let kind = made(&angled, &kit.document);
  let loaded = PlaneEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(PlaneEditor.build(&loaded, &kit.document).unwrap(), kind);

  let through = real_form(PlaneEditor, kit.shared(), FormMode::Create);
  through.set_choice(construct::TYPE, 2);
  assert!(!through.view().can_confirm && !visible(&through, construct::BASE));
  for (field, point) in [
    (construct::POINT_1, [0.0, 0.0, 5.0]),
    (construct::POINT_2, [10.0, 0.0, 5.0]),
    (construct::POINT_3, [0.0, 10.0, 5.0]),
  ] {
    through.set_refs(field, vec![RefValue::Point(point)]);
  }
  let model = preview_of(&through);
  let step = model.document().timeline().last().unwrap().id;
  let plane = model.plane_of(step).unwrap();
  assert!((plane.origin[2] - 5.0).abs() < 1e-9 || plane.normal[2].abs() > 0.999);
  let kind = made(&through, &kit.document);
  let loaded = PlaneEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(PlaneEditor.build(&loaded, &kit.document).unwrap(), kind);
  assert_eq!(through.candidates(construct::POINT_1, RefKind::Point)[0].0, "Origin");
}

#[test]
fn three_points_on_a_line_fail_in_the_kernel_and_the_step_keeps_its_error() {
  let (kit, ..) = small_block();
  let session = session_of(&kit.document);
  let form = real_form(PlaneEditor, session.document(), FormMode::Create);
  form.set_choice(construct::TYPE, 2);
  for (field, point) in [
    (construct::POINT_1, [0.0, 0.0, 0.0]),
    (construct::POINT_2, [5.0, 0.0, 0.0]),
    (construct::POINT_3, [10.0, 0.0, 0.0]),
  ] {
    form.set_refs(field, vec![RefValue::Point(point)]);
  }
  wait_for_preview(&form);
  assert!(
    matches!(form.preview_status(), PreviewStatus::Failed(_)),
    "{:?}",
    form.preview_status()
  );
  assert!(!form.view().can_confirm);
  form.confirm().unwrap().execute(&session).unwrap();
  wait_idle(&session);
  let document = session.document();
  assert!(matches!(document.timeline().last().unwrap().state, StepState::Error(_)));
  assert!(
    !session.model().unwrap().bodies().is_empty(),
    "the model before the plane stays usable"
  );
}

#[test]
fn an_axis_through_two_points_or_along_an_edge_is_kept_in_the_model() {
  let (kit, step, body) = small_block();
  let form = real_form(AxisEditor, kit.shared(), FormMode::Create);
  assert!(!form.view().can_confirm);
  form.set_refs(construct::POINT_1, vec![RefValue::Point([0.0; 3])]);
  form.set_refs(construct::POINT_2, vec![RefValue::Point([0.0, 0.0, 10.0])]);
  let model = preview_of(&form);
  let made_by = model.document().timeline().last().unwrap().id;
  let found = model.axis_of(made_by).expect("the axis");
  assert!(found.direction[2].abs() > 0.999);
  let kind = made(&form, &kit.document);
  let loaded = AxisEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(AxisEditor.build(&loaded, &kit.document).unwrap(), kind);

  let model = rebuilt(&kit.document);
  let along_x = edges_where(&model, body, step, |hint| {
    hint.normal.is_some_and(|direction| direction[0].abs() > 0.99)
  });
  let edge = real_form(AxisEditor, kit.shared(), FormMode::Create);
  edge.set_choice(construct::TYPE, 1);
  assert!(visible(&edge, construct::EDGE) && !visible(&edge, construct::POINT_1));
  edge.set_refs(construct::EDGE, vec![along_x[0].clone()]);
  let model = preview_of(&edge);
  let made_by = model.document().timeline().last().unwrap().id;
  assert!(model.axis_of(made_by).unwrap().direction[0].abs() > 0.999);
  let kind = made(&edge, &kit.document);
  assert!(matches!(&kind, StepKind::ConstructionAxis(step) if matches!(step.definition, AxisDefinition::Edge { .. })));
  let loaded = AxisEditor.load(&kind, &kit.document).unwrap();
  assert_eq!(AxisEditor.build(&loaded, &kit.document).unwrap(), kind);
}

#[test]
fn an_axis_through_one_point_twice_is_refused_by_the_kernel() {
  let (kit, ..) = small_block();
  let session = session_of(&kit.document);
  let form = real_form(AxisEditor, session.document(), FormMode::Create);
  form.set_refs(construct::POINT_1, vec![RefValue::Point([1.0, 2.0, 3.0])]);
  form.set_refs(construct::POINT_2, vec![RefValue::Point([1.0, 2.0, 3.0])]);
  wait_for_preview(&form);
  assert!(matches!(form.preview_status(), PreviewStatus::Failed(_)));
  form.confirm().unwrap().execute(&session).unwrap();
  wait_idle(&session);
  assert!(matches!(
    session.document().timeline().last().unwrap().state,
    StepState::Error(_)
  ));
}

#[test]
fn a_construction_axis_can_be_the_axis_of_a_pattern_and_is_listed() {
  let (mut kit, _, body) = small_block();
  let axis_step = kit.add(
    StepKind::ConstructionAxis(daidalos_model::document::ConstructionAxisStep {
      definition: AxisDefinition::ThroughPoints {
        points: [
          [
            Expression::new("0").unwrap(),
            Expression::new("0").unwrap(),
            Expression::new("0").unwrap(),
          ],
          [
            Expression::new("1 mm").unwrap(),
            Expression::new("0").unwrap(),
            Expression::new("0").unwrap(),
          ],
        ],
      },
    }),
    "Axis 1",
  );
  let form = real_form(PatternEditor, kit.shared(), FormMode::Create);
  let listed = form.candidates(pattern::DIRECTION_A, RefKind::Axis);
  assert!(listed.iter().any(|(label, _)| label == "Axis 1"));
  form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
  form.set_refs(
    pattern::DIRECTION_A,
    vec![RefValue::Axis(AxisRef::Construction { step: axis_step })],
  );
  form.set_text(pattern::COUNT_A, "2");
  form.set_text(pattern::SPACING_A, "20 mm");
  let model = preview_of(&form);
  near(volume(&model, body), 1000.0);
  assert!(
    !form.overlay().is_empty(),
    "the construction axis is drawn while the pattern is edited"
  );
}

// ----- Tester pass on FR-25 / FR-26 (T-135): the Scale dialog per axis -----

mod scale_axes_attack {
  use super::*;
  use crate::forms::handles::FormHandles;

  /// Two blocks, the second one hidden: 10 x 10 x 5 at the origin and 10 x 10 x 5 at x = 40.
  fn two_blocks() -> (Kit, BodyId, BodyId) {
    let mut kit = Kit::new();
    let (_, _, first) = kit.block(XY, (0.0, 0.0), (10.0, 10.0), "5 mm", "A");
    let (_, _, second) = kit.block(XY, (40.0, 0.0), (10.0, 10.0), "5 mm", "B");
    (kit, first, second)
  }

  fn per_axis_form(kit: &Kit, bodies: &[BodyId], factors: [&str; 3]) -> Rc<FormSession> {
    let form = real_form(ScaleEditor, kit.shared(), FormMode::Create);
    form.set_refs(transform::BODIES, bodies.iter().copied().map(RefValue::Body).collect());
    form.set_bool(transform::UNIFORM, false);
    for (id, text) in [transform::FACTOR_X, transform::FACTOR_Y, transform::FACTOR_Z]
      .into_iter()
      .zip(factors)
    {
      form.set_text(id, text);
    }
    form
  }

  #[test]
  fn hostile_per_axis_texts_block_the_dialog_and_never_reach_the_kernel() {
    let (kit, _, body) = small_block();
    for text in [
      "0",
      "-1",
      "-0.001",
      "0.0009",
      "1000.1",
      "1e999",
      "1e-999",
      "nan",
      "inf",
      "-inf",
      "infinity",
      "1/0",
      "0/0",
      "sqrt(-1)",
      "",
      " ",
      "2 mm",
      "2 deg",
      "((",
      "1..2",
      "99999999999999999999999",
    ] {
      for field in [transform::FACTOR_X, transform::FACTOR_Y, transform::FACTOR_Z] {
        let form = per_axis_form(&kit, &[body], ["1", "1", "1"]);
        form.set_text(field, text);
        assert!(status(&form, field).is_problem(), "{field} = {text:?}");
        assert!(!form.view().can_confirm, "{field} = {text:?} must block OK");
      }
    }
    // the inclusive ends are fine
    for text in ["0.001", "1000", "1e3", "1e-3", "500*2", "2/2000"] {
      let form = per_axis_form(&kit, &[body], ["1", "1", "1"]);
      form.set_text(transform::FACTOR_Y, text);
      assert!(!status(&form, transform::FACTOR_Y).is_problem(), "{text:?}");
      assert!(form.view().can_confirm, "{text:?}");
    }
  }

  #[test]
  fn the_uniform_switch_keeps_what_was_typed_in_both_modes() {
    let (kit, _, body) = small_block();
    let form = scale_about(&kit, body, 0);
    form.set_text(transform::FACTOR, "3");
    form.set_bool(transform::UNIFORM, false);
    // the three factors start at 1 (the uniform factor is not copied over)
    for id in [transform::FACTOR_X, transform::FACTOR_Y, transform::FACTOR_Z] {
      assert_eq!(form.values().text(id), "1");
    }
    form.set_text(transform::FACTOR_X, "2");
    form.set_text(transform::FACTOR_Z, "0.5");
    form.set_bool(transform::UNIFORM, true);
    assert_eq!(form.values().text(transform::FACTOR), "3", "the uniform factor is kept");
    let StepKind::Scale(step) = made(&form, &kit.document) else {
      panic!("a scale")
    };
    assert!(step.factors.is_none(), "uniform: one factor, no per-axis ones");
    assert_eq!(step.factor.as_str(), "3");
    form.set_bool(transform::UNIFORM, false);
    assert_eq!(
      form.values().text(transform::FACTOR_X),
      "2",
      "the per-axis values are kept"
    );
    assert_eq!(form.values().text(transform::FACTOR_Z), "0.5");
    // a bad hidden factor must not block a uniform scale
    form.set_text(transform::FACTOR_Y, "0");
    form.set_bool(transform::UNIFORM, true);
    assert!(form.view().can_confirm, "a hidden bad per-axis field does not block");
    form.set_bool(transform::UNIFORM, false);
    assert!(!form.view().can_confirm);
  }

  #[test]
  fn a_per_axis_preview_scales_the_bounds_by_exactly_the_factors_about_the_common_centre() {
    let (kit, first, second) = two_blocks();
    let form = per_axis_form(&kit, &[first, second], ["2", "3", "0.5"]);
    let model = preview_of(&form);
    // the common box is 0..50 x 0..10 x 0..5, centre (25, 5, 2.5); the blocks keep their distance ratio per axis
    assert_bounds(&model, first, [-25.0, -10.0, 1.25], [-5.0, 20.0, 3.75]);
    assert_bounds(&model, second, [55.0, -10.0, 1.25], [75.0, 20.0, 3.75]);
    assert!(hint(&form, transform::UNIFORM).unwrap().contains("approximated"));
  }

  #[test]
  fn the_message_about_approximated_surfaces_follows_the_values() {
    let (kit, _, body) = small_block();
    let form = per_axis_form(&kit, &[body], ["2", "2", "2"]);
    assert!(
      hint(&form, transform::UNIFORM).is_none(),
      "three equal factors: nothing to say"
    );
    form.set_text(transform::FACTOR_Y, "2.5");
    assert!(hint(&form, transform::UNIFORM).unwrap().contains("approximated"));
    form.set_text(transform::FACTOR_Y, "2");
    assert!(hint(&form, transform::UNIFORM).is_none());
    form.set_bool(transform::UNIFORM, true);
    assert!(hint(&form, transform::UNIFORM).is_none(), "uniform: never");
  }

  /// FINDING S-2 (low): the message compares the texts, not the values, so `2` and `1+1` (or `2.0`) show the warning
  /// although the factors are equal and the kernel scales uniformly (nothing is approximated).
  #[test]
  fn equal_factors_written_differently_do_not_show_the_message() {
    let (kit, _, body) = small_block();
    let form = per_axis_form(&kit, &[body], ["2", "1+1", "2.0"]);
    assert!(
      hint(&form, transform::UNIFORM).is_none(),
      "{:?}",
      hint(&form, transform::UNIFORM)
    );
  }

  #[test]
  fn a_parameter_in_a_factor_is_a_number_and_a_formula_locks_only_its_handle() {
    let (mut kit, _, body) = small_block();
    kit
      .document
      .set_parameter(daidalos_model::parameters::Parameter {
        name: "k".into(),
        expression: "2".into(),
        unit: daidalos_model::expr::Unit::None,
        comment: String::new(),
      })
      .unwrap();
    let form = per_axis_form(&kit, &[body], ["k", "k/2", "1"]);
    form.set_base_model(Some(rebuilt(&kit.document)));
    assert!(form.view().can_confirm, "{:?}", status(&form, transform::FACTOR_X));
    assert_bounds(&preview_of(&form), body, [-5.0, 0.0, 0.0], [15.0, 10.0, 5.0]);
    let host = FormHandles::host(&form);
    let handles = host.handles();
    assert_eq!(handles.len(), 3);
    assert!(
      handles[0].locked.is_some() && handles[1].locked.is_some(),
      "formulas are never overwritten"
    );
    assert!(handles[2].locked.is_none());
    host.set_value("factor-x", 99.0);
    assert_eq!(
      form.values().text(transform::FACTOR_X),
      "k",
      "the drag did not touch the parameter"
    );
    host.set_value("factor-z", 20.0);
    assert!(form.values().text(transform::FACTOR_Z).parse::<f64>().is_ok());
  }

  #[test]
  fn the_handles_of_a_non_uniform_scale_follow_the_fixed_point_on_the_far_side() {
    let (kit, _, body) = small_block();
    // a point beyond the block: every axis reaches back towards the origin (negative direction)
    let form = per_axis_form(&kit, &[body], ["2", "1", "1"]);
    form.set_base_model(Some(rebuilt(&kit.document)));
    form.set_choice(transform::ABOUT, 3);
    form.set_refs(transform::CENTRE_POINT, vec![RefValue::Point([50.0, 50.0, 50.0])]);
    let host = FormHandles::host(&form);
    let handles = host.handles();
    assert_eq!(handles.len(), 3);
    let x = &handles[0];
    // factor 2 sits at twice the reach (the far corner is at x = 0, so 50 away); the reference may be signed
    assert!((x.value.abs() - 100.0).abs() < 1e-3, "{}", x.value);
    // dragging to the 1.5x position writes 1.5, not -1.5 or 0.001
    host.set_value("factor-x", x.value.signum() * 75.0);
    assert_eq!(form.values().text(transform::FACTOR_X), "1.5");
    // dragging the other way through zero stays inside the range
    host.set_value("factor-x", -x.value.signum() * 500.0);
    let text = form.values().text(transform::FACTOR_X).to_string();
    assert_eq!(text, "0.001", "{text}");
    host.set_value("factor-x", x.value.signum() * 1e9);
    assert_eq!(form.values().text(transform::FACTOR_X), "1000");
    host.set_value("factor-x", f64::NAN);
    host.set_value("factor-y", f64::INFINITY);
    host.set_value("factor-z", f64::NEG_INFINITY);
    for id in [transform::FACTOR_X, transform::FACTOR_Y, transform::FACTOR_Z] {
      let text = form.values().text(id).to_string();
      assert!(text.parse::<f64>().is_ok_and(f64::is_finite), "{id}: {text:?}");
      assert!(!status(&form, id).is_problem(), "{id}: {text:?}");
    }
  }

  #[test]
  fn a_per_axis_step_edited_later_opens_unchecked_as_non_uniform_and_keeps_its_formulas() {
    let (kit, _, body) = small_block();
    let form = per_axis_form(&kit, &[body], ["2", "1", "0.5"]);
    form.set_choice(transform::ABOUT, 1);
    let kind = made(&form, &kit.document);
    let loaded = ScaleEditor.load(&kind, &kit.document).unwrap();
    assert!(!loaded.flag(transform::UNIFORM));
    assert_eq!(loaded.choice(transform::ABOUT), 1);
    assert_eq!(ScaleEditor.build(&loaded, &kit.document).unwrap(), kind);
    // the unused uniform factor of a per-axis step is "1" and is not shown
    let StepKind::Scale(step) = &kind else {
      panic!("a scale")
    };
    assert_eq!(step.factor.as_str(), "1");
  }
}
