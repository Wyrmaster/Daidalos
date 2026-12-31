//! Tester attacks on the Create/Edit bar (AC-20.4): buttons when the bodies are gone from the model, suppressed or
//! rolled back.

use std::rc::Rc;
use std::time::{Duration, Instant};

use super::builtin;
use super::edit_bar::buttons;
use crate::session::{RowKey, Session};
use crate::viewport::demo::build_demo_with_engine;

fn block_session() -> Rc<Session> {
  let (model, engine) = build_demo_with_engine("block").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  session
}

fn wait_idle(session: &Session) {
  let started = Instant::now();
  while session.poll() {
    assert!(
      started.elapsed() < Duration::from_secs(60),
      "the rebuild did not finish"
    );
    std::thread::sleep(Duration::from_millis(5));
  }
}

fn fillet_enabled(session: &crate::session::Session) -> bool {
  let registry = builtin::registry();
  buttons(&registry, &session.snapshot(), &|_| None)
    .iter()
    .find(|button| button.id == builtin::FILLET)
    .map(|button| button.enabled)
    .unwrap()
}

#[test]
fn the_bar_enables_fillet_with_a_body_of_a_built_step() {
  let session = block_session();
  assert!(fillet_enabled(&session));
}

#[test]
fn the_bar_disables_fillet_when_the_only_solid_comes_from_a_suppressed_step() {
  let session = block_session();
  let extrude = session
    .document()
    .timeline()
    .iter()
    .find(|step| step.name == "Block extrude")
    .unwrap()
    .id;
  session.set_suppressed(&RowKey::Step(extrude), true).unwrap();
  wait_idle(&session);
  assert!(
    session
      .snapshot()
      .model
      .as_ref()
      .is_none_or(|model| model.body(daidalos_model::document::BodyId(1)).is_none())
  );
  assert!(
    !fillet_enabled(&session),
    "Fillet needs a solid body, and the model has none"
  );
}

fn enabled(session: &Session, id: &str) -> bool {
  let registry = builtin::registry();
  buttons(&registry, &session.snapshot(), &|_| None)
    .iter()
    .find(|button| button.id == id)
    .map(|button| button.enabled)
    .unwrap()
}

#[test]
fn the_bar_disables_every_body_tool_when_the_step_is_rolled_back() {
  let session = block_session();
  let sketch = session
    .document()
    .timeline()
    .iter()
    .find(|step| step.name == "Block sketch")
    .unwrap()
    .id;
  session.set_rollback(Some(sketch)).unwrap();
  wait_idle(&session);
  for id in [builtin::FILLET, builtin::MOVE, builtin::SCALE] {
    assert!(!enabled(&session, id), "{id} needs a body and the model has none");
  }
  assert!(!builtin::can_combine(&session.snapshot()));
  session.set_rollback(None).unwrap();
  wait_idle(&session);
  assert!(enabled(&session, builtin::FILLET));
}

#[test]
fn a_suppressed_step_leaves_no_built_solid() {
  let session = block_session();
  assert_eq!(builtin::built_solids(&session.snapshot()).len(), 1);
  let extrude = session
    .document()
    .timeline()
    .iter()
    .find(|step| step.name == "Block extrude")
    .unwrap()
    .id;
  session.set_suppressed(&RowKey::Step(extrude), true).unwrap();
  wait_idle(&session);
  assert!(builtin::built_solids(&session.snapshot()).is_empty());
  assert!(!enabled(&session, builtin::MOVE));
}

#[test]
fn join_is_not_offered_for_one_solid_and_one_mesh_body() {
  let (model, engine) = build_demo_with_engine("heavy").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let snapshot = session.snapshot();
  let bodies: Vec<_> = snapshot.document.bodies().iter().map(|body| body.id).collect();
  assert_eq!(bodies.len(), 2, "the heavy demo has a plate and a scan");
  assert!(!builtin::can_combine(&snapshot), "the dialog offers one solid only");
  assert!(!super::context_menu::combine_offered(&snapshot, &bodies));
  assert!(enabled(&session, builtin::MOVE), "move also works on the mesh body");
}

#[test]
fn join_is_offered_for_two_built_solids() {
  let (model, engine) = build_demo_with_engine("bracket").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let snapshot = session.snapshot();
  let bodies: Vec<_> = snapshot.document.bodies().iter().map(|body| body.id).collect();
  assert!(builtin::can_combine(&snapshot));
  assert!(super::context_menu::combine_offered(&snapshot, &bodies));
  assert!(!super::context_menu::combine_offered(&snapshot, &bodies[..1]));
}

#[test]
fn with_only_a_mesh_body_left_the_bar_offers_move_and_scale_but_no_solid_tool_and_no_join() {
  let (model, engine) = build_demo_with_engine("heavy").unwrap();
  let session = Session::new();
  session.load_built(engine, model);
  let plate_step = session
    .document()
    .bodies()
    .iter()
    .find_map(|body| match body.kind {
      daidalos_model::document::BodyKind::Solid { created_by } => Some(created_by),
      _ => None,
    })
    .expect("the plate");
  session.set_suppressed(&RowKey::Step(plate_step), true).unwrap();
  wait_idle(&session);
  assert!(builtin::built_solids(&session.snapshot()).is_empty());
  assert!(enabled(&session, builtin::MOVE), "a mesh body can be moved");
  assert!(enabled(&session, builtin::SCALE), "and scaled");
  assert!(!enabled(&session, builtin::FILLET), "fillet has no solid to work on");
  assert!(!builtin::can_combine(&session.snapshot()));
}

#[test]
fn with_an_empty_document_every_tool_that_needs_something_says_what_it_needs() {
  let session = Session::new();
  let registry = builtin::registry();
  let shown = buttons(&registry, &session.snapshot(), &|_| Some("Ctrl+K".to_string()));
  assert!(!shown.is_empty());
  for button in &shown {
    if button.enabled {
      assert!(!button.tip.contains(": "), "{}: {}", button.id, button.tip);
    } else {
      assert!(button.tip.contains(": Needs"), "{}: {}", button.id, button.tip);
    }
    assert!(button.tip.starts_with(button.label), "{}", button.tip);
  }
  let sketch = shown.iter().find(|button| button.id == builtin::SKETCH).unwrap();
  assert!(sketch.enabled, "a sketch needs nothing");
}
