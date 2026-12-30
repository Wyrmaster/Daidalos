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
#[ignore = "bug F-2: with the only extrude suppressed (no body in the model) the Fillet button stays enabled"]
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
