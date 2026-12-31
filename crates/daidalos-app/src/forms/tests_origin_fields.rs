//! Tester pass on AC-27.4: every axis and plane field of every dialog (the list in `docs/dev/axis-plane-fields.md`) asks for
//! origin axes or planes when it is the field that waits, takes the value an origin pick gives (the very function the picker
//! calls, `capture::origin_value`) and replaces what was in it before, a face included. The viewport's own part (hover, click,
//! quads shown only while asked) is in the real-input flow (`smoke_flow_attack_origin.rs`).

use daidalos_model::document::{AxisRef, BodyId, OriginAxis, OriginPlane, PlaneRef, StepId};
use std::rc::Rc;

use super::capture::{origin_value, origin_wanted};
use super::construct::{self, PlaneEditor};
use super::draft::{self, DraftEditor};
use super::extrude::{self, ExtrudeEditor};
use super::field::{RefKind, RefValue};
use super::mirror::{self, MirrorEditor};
use super::pattern::{self, PatternEditor};
use super::revolve::{self, RevolveEditor};
use super::session::{FormMode, FormSession};
use super::testkit::{Kit, faces_where, real_form, rebuilt};
use super::transform::{self, MoveEditor};
use crate::viewport::origin::OriginPick;

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

struct Block {
  kit: Kit,
  sketch: StepId,
  step: StepId,
  body: BodyId,
}

fn block() -> Block {
  let mut kit = Kit::new();
  let (sketch, step, body) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "Block");
  Block {
    kit,
    sketch,
    step,
    body,
  }
}

fn form_with(editor: impl super::editor::StepEditor + 'static, block: &Block) -> Rc<FormSession> {
  let form = real_form(editor, block.kit.shared(), FormMode::Create);
  form.set_base_model(Some(rebuilt(&block.kit.document)));
  form
}

fn top(block: &Block) -> Vec<RefValue> {
  let model = rebuilt(&block.kit.document);
  faces_where(&model, block.body, block.step, |hint| {
    hint.normal.is_some_and(|normal| normal[2] > 0.999)
  })
}

/// The origin picks of a kind of field: the three axes or the three planes.
fn picks(kind: RefKind) -> Vec<OriginPick> {
  match kind {
    RefKind::Axis => [OriginAxis::X, OriginAxis::Y, OriginAxis::Z]
      .map(OriginPick::Axis)
      .to_vec(),
    _ => [OriginPlane::Xy, OriginPlane::Xz, OriginPlane::Yz]
      .map(OriginPick::Plane)
      .to_vec(),
  }
}

/// The field `id` of kind `kind` is the one the form asks for; every origin pick fills it exactly like the list choice and
/// a second pick replaces the first (the field holds one reference); the field is not asked for any more once filled.
fn check_field(form: &Rc<FormSession>, id: &'static str, kind: RefKind, what: &str) {
  assert_eq!(
    form.asked(),
    Some((id, kind)),
    "{what}: the form asks for {:?}",
    form.asked()
  );
  let wanted = origin_wanted(kind);
  assert!(wanted.any() && (wanted.axes == (kind == RefKind::Axis)), "{what}");
  for pick in picks(kind) {
    let value = origin_value(kind, pick).unwrap_or_else(|| panic!("{what}: {pick:?} gives no value"));
    form.set_refs(id, vec![value.clone()]);
    assert_eq!(form.values().refs(id), vec![value], "{what}: {pick:?}");
    // A field in select mode keeps asking after it was filled (AC-17.x); one that waits does not.
    if !what.contains("Select on") {
      assert_ne!(
        form.asked().map(|(asked, _)| asked),
        Some(id),
        "{what}: filled, asked again"
      );
    }
    form.set_refs(id, Vec::new());
    assert_eq!(form.asked(), Some((id, kind)), "{what}: emptied, asked again");
  }
  // The other kind of origin pick gives nothing for this field.
  let other = if kind == RefKind::Axis {
    OriginPick::Plane(OriginPlane::Xy)
  } else {
    OriginPick::Axis(OriginAxis::X)
  };
  assert_eq!(origin_value(kind, other), None, "{what}");
}

#[test]
fn rotate_asks_for_an_axis() {
  let block = block();
  let form = form_with(MoveEditor, &block);
  form.set_bool(transform::ROTATE, true);
  form.set_refs(transform::BODIES, vec![RefValue::Body(block.body)]);
  check_field(&form, transform::AXIS, RefKind::Axis, "Rotate");
}

#[test]
fn the_pattern_asks_for_each_of_its_three_axis_fields() {
  let block = block();
  let form = form_with(PatternEditor, &block);
  form.set_refs(pattern::BODIES, vec![RefValue::Body(block.body)]);
  check_field(&form, pattern::DIRECTION_A, RefKind::Axis, "Pattern direction");
  form.set_refs(
    pattern::DIRECTION_A,
    vec![RefValue::Axis(AxisRef::Origin { axis: OriginAxis::X })],
  );
  form.set_bool(pattern::SECOND, true);
  check_field(&form, pattern::DIRECTION_B, RefKind::Axis, "Pattern second direction");
  form.set_choice(pattern::KIND, 1);
  check_field(&form, pattern::AXIS, RefKind::Axis, "Circular pattern axis");
}

#[test]
fn revolve_mirror_and_draft_ask_for_their_axis_and_planes() {
  let block = block();
  let form = form_with(RevolveEditor, &block);
  form.set_refs(revolve::PROFILE, vec![block.kit.profile_value(block.sketch)]);
  check_field(&form, revolve::AXIS, RefKind::Axis, "Revolve axis");

  let form = form_with(MirrorEditor, &block);
  form.set_refs(mirror::BODIES, vec![RefValue::Body(block.body)]);
  check_field(&form, mirror::PLANE, RefKind::Plane, "Mirror plane");

  let form = form_with(DraftEditor, &block);
  form.set_refs(draft::FACES, top(&block));
  // The neutral plane is empty and asked for; the pull direction holds Z and is asked for while its Select is on.
  check_field(&form, draft::PLANE, RefKind::Plane, "Draft neutral plane");
  form.set_selecting(Some((draft::PULL, RefKind::Axis)));
  check_field(&form, draft::PULL, RefKind::Axis, "Draft pull direction (Select on)");
  form.set_selecting(None);
}

#[test]
fn the_construction_plane_asks_for_its_base_and_its_angle_axis() {
  let block = block();
  let form = form_with(PlaneEditor, &block);
  check_field(&form, construct::BASE, RefKind::Plane, "Construction plane base");
  form.set_choice(construct::TYPE, 1);
  assert_eq!(
    form.asked().map(|(id, _)| id),
    Some(construct::BASE),
    "the base is asked first at an angle"
  );
  form.set_refs(construct::BASE, vec![RefValue::Plane(XY)]);
  check_field(&form, construct::AXIS, RefKind::Axis, "Construction plane angle axis");
}

#[test]
fn an_extent_to_a_plane_takes_an_origin_plane_and_replaces_a_face_plane_and_back() {
  let mut block = block();
  let second = block.kit.add(
    super::testkit::rectangle_on(XY, (100.0, 0.0), (10.0, 10.0)),
    "Second sketch",
  );
  let face = top(&block);
  let form = form_with(ExtrudeEditor, &block);
  form.set_refs(extrude::PROFILE, vec![block.kit.profile_value(second)]);
  form.set_choice(extrude::EXTENT, 3);
  check_field(&form, extrude::TO_PLANE, RefKind::Plane, "Extent to a plane");
  // The field takes a face as a plane too; an origin pick replaces it, and the face replaces the origin plane again.
  let RefValue::Face(face) = face[0].clone() else {
    panic!("a face");
  };
  let as_plane = RefValue::Plane(PlaneRef::Face { face });
  form.set_refs(extrude::TO_PLANE, vec![as_plane.clone()]);
  let origin = origin_value(RefKind::Plane, OriginPick::Plane(OriginPlane::Yz)).unwrap();
  form.set_refs(extrude::TO_PLANE, vec![origin.clone()]);
  assert_eq!(form.values().refs(extrude::TO_PLANE), vec![origin]);
  form.set_refs(extrude::TO_PLANE, vec![as_plane.clone()]);
  assert_eq!(form.values().refs(extrude::TO_PLANE), vec![as_plane]);
}
