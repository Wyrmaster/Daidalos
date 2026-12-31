//! Tester pass on FR-24 and AC-26.7 against the dialogs: a group of bodies handed to Move, with one member hidden. The
//! expansion of a group (`Document::expand_bodies`, what the browser's selection gives the body field) takes the hidden
//! member as well (AC-24.5 says "as if they were selected one by one": a hidden body cannot be clicked in the viewport but
//! can be picked in the browser, so the wording leaves it open; this pins what the code does today), the Move moves it, the
//! handles of Move sit at the common centre of all members, hidden ones included (AC-26.7), and the hidden member stays
//! hidden.

use daidalos_kernel::Kernel;
use daidalos_model::document::{BodyId, GroupKind, OriginPlane, PlaneRef, StepKind};
use glam::Vec3;

use super::field::RefValue;
use super::handles::FormHandles;
use super::session::FormMode;
use super::testkit::{Kit, real_form, rebuilt, session_of, wait_idle};
use super::transform::{self, MoveEditor};
use crate::viewport::handles::HandleShape;

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

/// Two blocks, 10..50 x 0..20 x 0..10 and 100..110 x 0..10 x 0..10, in one group; the second one hidden.
fn grouped() -> (Kit, [BodyId; 2], daidalos_model::document::GroupId) {
  let mut kit = Kit::new();
  let (_, _, first) = kit.block(XY, (10.0, 0.0), (40.0, 20.0), "10 mm", "First");
  let (_, _, second) = kit.block(XY, (100.0, 0.0), (10.0, 10.0), "10 mm", "Second");
  let group = kit
    .document
    .create_group("Both".to_string(), GroupKind::Bodies, None)
    .unwrap();
  for body in [first, second] {
    kit
      .document
      .move_item(daidalos_model::document::GroupItem::Body(body), Some(group), None)
      .unwrap();
  }
  kit.document.set_body_visible(second, false).unwrap();
  (kit, [first, second], group)
}

fn x_of(kit: &Kit, body: BodyId, session: &crate::session::Session) -> (f64, f64) {
  let _ = kit;
  let model = session.current_model().expect("a model");
  let kernel = Kernel::lock();
  let bounds = kernel.bounding_box(model.body(body).expect("built")).unwrap();
  (bounds.min[0], bounds.max[0])
}

#[test]
fn a_selected_group_with_a_hidden_member_hands_both_bodies_to_the_dialog() {
  let (kit, [first, second], group) = grouped();
  let taken = kit.document.expand_bodies(&[], &[group]);
  assert_eq!(taken, vec![first, second], "the hidden member is taken too");
  assert!(!kit.document.body(second).unwrap().visible);
}

#[test]
fn move_on_a_group_moves_the_hidden_member_too_and_keeps_it_hidden_and_its_handles_sit_at_the_common_centre() {
  let (kit, [first, second], group) = grouped();
  let taken = kit.document.expand_bodies(&[], &[group]);
  let model = rebuilt(&kit.document);
  let form = real_form(MoveEditor, kit.shared(), FormMode::Create);
  form.set_base_model(Some(model));
  form.set_refs(transform::BODIES, taken.into_iter().map(RefValue::Body).collect());
  // AC-26.7: the arrows sit at the centre of the box of all members: x 10..110, y 0..20, z 0..10.
  let host = FormHandles::host(&form);
  let handles = host.handles();
  assert_eq!(handles.len(), 3);
  for handle in &handles {
    let HandleShape::Arrow { origin, .. } = handle.shape else {
      panic!("an arrow");
    };
    assert!(
      (origin - Vec3::new(60.0, 10.0, 5.0)).length() < 1e-3,
      "{} at {origin:?}",
      handle.id
    );
  }
  form.set_text(transform::X, "25");
  let session = session_of(&kit.document);
  form.confirm().unwrap().execute(&session).unwrap();
  wait_idle(&session);
  assert_eq!(x_of(&kit, first, &session), (35.0, 75.0));
  assert_eq!(
    x_of(&kit, second, &session),
    (125.0, 135.0),
    "the hidden member moved with the group"
  );
  let document = session.document();
  assert!(!document.body(second).unwrap().visible, "and is still hidden");
  assert!(document.body(first).unwrap().visible);
  assert!(matches!(document.timeline().last().unwrap().kind, StepKind::Move(_)));
}

#[test]
fn a_group_dissolved_while_the_dialog_is_open_leaves_the_body_list_alone() {
  // The dialog keeps the bodies it was given: a group dissolved afterwards does not change the field.
  let (mut kit, [first, second], group) = grouped();
  let taken = kit.document.expand_bodies(&[], &[group]);
  let form = real_form(MoveEditor, kit.shared(), FormMode::Create);
  form.set_refs(transform::BODIES, taken.iter().copied().map(RefValue::Body).collect());
  kit.document.dissolve_group(group).unwrap();
  assert_eq!(
    kit.document.expand_bodies(&[], &[group]),
    Vec::<BodyId>::new(),
    "a gone group gives nothing"
  );
  assert_eq!(form.values().refs(transform::BODIES).len(), 2);
  let _ = (first, second);
}
