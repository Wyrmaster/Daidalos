//! T-16: rollback marker, rename, suppress, reorder, delete with flagging and storing rebuild states.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::rebuild_support::{plate, rebuild};
use super::support::{expression, extrude_kind, sample_document, sketch_kind};
use crate::document::{BodyId, Document, DocumentError, MoveStep, StepId, StepKind, StepState, from_json, to_json};
use crate::rebuild::{Engine, StepStatus};

/// Sketch 1, Extrude 2 (makes body 1), Sketch 3, Move 4 (uses body 1), Extrude 5 (of sketch 3).
struct Fixture {
  document: Document,
  sketch: StepId,
  extrude: StepId,
  sketch_two: StepId,
  mover: StepId,
  extrude_two: StepId,
}

fn fixture() -> Fixture {
  let mut document = sample_document();
  let sketch = document.timeline()[0].id;
  let extrude = document.timeline()[1].id;
  let sketch_two = document.add_step(None, sketch_kind()).unwrap();
  let mover = document
    .add_step(
      None,
      StepKind::Move(MoveStep {
        bodies: vec![BodyId(1)],
        translation: [expression("1"), expression("0"), expression("0")],
        rotation: None,
        copy: false,
      }),
    )
    .unwrap();
  let extrude_two = document.add_step(None, extrude_kind(sketch_two)).unwrap();
  Fixture {
    document,
    sketch,
    extrude,
    sketch_two,
    mover,
    extrude_two,
  }
}

fn order(document: &Document) -> Vec<StepId> {
  document.timeline().iter().map(|step| step.id).collect()
}

fn assert_valid(document: &Document) {
  document.validate().unwrap();
  assert_eq!(&from_json(&to_json(document).unwrap()).unwrap(), document);
}

#[test]
fn the_rollback_marker_is_set_cleared_and_checked() {
  let mut f = fixture();
  f.document.set_rollback(Some(f.extrude)).unwrap();
  assert_eq!(f.document.rollback(), Some(f.extrude));
  assert!(matches!(
    f.document.set_rollback(Some(StepId(99))),
    Err(DocumentError::UnknownStep(_))
  ));
  assert_eq!(
    f.document.rollback(),
    Some(f.extrude),
    "a refused marker changes nothing"
  );
  f.document.set_rollback(None).unwrap();
  assert_eq!(f.document.rollback(), None);
  assert_valid(&f.document);
}

#[test]
fn a_step_added_while_rolled_back_goes_after_the_marker_and_moves_it() {
  let mut f = fixture();
  let before = order(&f.document);
  f.document.set_rollback(Some(f.extrude)).unwrap();
  let added = f.document.add_step(None, sketch_kind()).unwrap();
  let mut expected = before.clone();
  expected.insert(2, added);
  assert_eq!(order(&f.document), expected, "later steps are kept, in order");
  assert_eq!(f.document.rollback(), Some(added));
  let again = f.document.add_step(None, sketch_kind()).unwrap();
  assert_eq!(f.document.step_index(again), Some(3));
  assert_valid(&f.document);
}

#[test]
fn a_refused_step_while_rolled_back_changes_nothing() {
  let mut f = fixture();
  f.document.set_rollback(Some(f.sketch)).unwrap();
  let snapshot = f.document.clone();
  assert!(f.document.add_step(None, extrude_kind(StepId(99))).is_err());
  assert_eq!(f.document, snapshot);
}

#[test]
fn insert_at_a_position_keeps_the_marker_on_its_step() {
  let mut f = fixture();
  f.document.set_rollback(Some(f.extrude)).unwrap();
  let added = f.document.insert_step(0, None, sketch_kind()).unwrap();
  assert_eq!(f.document.step_index(added), Some(0));
  assert_eq!(f.document.rollback(), Some(f.extrude));
  assert!(f.document.insert_step(0, None, extrude_kind(f.sketch_two)).is_err());
  assert_valid(&f.document);
}

#[test]
fn renaming_follows_the_unique_name_rules() {
  let mut f = fixture();
  f.document.rename_step(f.sketch, "Base".into()).unwrap();
  assert_eq!(f.document.step(f.sketch).unwrap().name, "Base");
  f.document.rename_step(f.sketch, "base".into()).unwrap();
  let snapshot = f.document.clone();
  assert!(matches!(
    f.document.rename_step(f.extrude, "BASE".into()),
    Err(DocumentError::DuplicateName(_))
  ));
  assert!(matches!(
    f.document.rename_step(f.extrude, "  ".into()),
    Err(DocumentError::InvalidName { .. })
  ));
  assert!(matches!(
    f.document.rename_step(StepId(99), "X".into()),
    Err(DocumentError::UnknownStep(_))
  ));
  assert_eq!(f.document, snapshot);
  assert_valid(&f.document);
}

#[test]
fn suppress_and_unsuppress() {
  let mut f = fixture();
  f.document.set_suppressed(f.extrude_two, true).unwrap();
  assert_eq!(f.document.step(f.extrude_two).unwrap().state, StepState::Suppressed);
  f.document.set_suppressed(f.extrude_two, true).unwrap();
  f.document.set_suppressed(f.extrude_two, false).unwrap();
  assert_eq!(f.document.step(f.extrude_two).unwrap().state, StepState::Stale);
  f.document.set_suppressed(f.extrude_two, false).unwrap();
  assert_eq!(f.document.step(f.extrude_two).unwrap().state, StepState::Stale);
  f.document.set_suppressed(f.extrude, true).unwrap();
  assert!(matches!(
    f.document.set_suppressed(StepId(99), true),
    Err(DocumentError::UnknownStep(_))
  ));
  assert_valid(&f.document);
}

#[test]
fn an_independent_step_moves_freely() {
  let mut f = fixture();
  f.document.move_step(f.sketch_two, 0).unwrap();
  assert_eq!(order(&f.document)[0], f.sketch_two);
  f.document.move_step(f.sketch_two, 4).unwrap_err();
  assert_eq!(f.document.step_index(f.sketch_two), Some(0));
  assert_valid(&f.document);
}

#[test]
fn a_step_cannot_move_before_what_it_depends_on() {
  let mut f = fixture();
  let snapshot = f.document.clone();
  let blocked = f.document.move_step(f.extrude, 0).unwrap_err();
  assert!(matches!(&blocked, DocumentError::MoveBlocked { message, .. } if message.contains("Sketch")));
  let by_body = f.document.move_step(f.mover, 1).unwrap_err();
  assert!(
    matches!(&by_body, DocumentError::MoveBlocked { message, .. } if message.contains("Extrude")),
    "{by_body}"
  );
  assert_eq!(f.document, snapshot);
}

#[test]
fn a_step_cannot_move_after_what_depends_on_it() {
  let mut f = fixture();
  let snapshot = f.document.clone();
  let blocked = f.document.move_step(f.sketch, 1).unwrap_err();
  assert!(
    matches!(&blocked, DocumentError::MoveBlocked { step, message } if *step == f.sketch && message.contains("Extrude"))
  );
  assert!(
    f.document.move_step(f.extrude, 3).is_err(),
    "the move step needs the body"
  );
  assert!(f.document.move_step(f.sketch_two, 4).is_err());
  assert_eq!(f.document, snapshot);
  f.document.move_step(f.sketch, 0).unwrap();
}

#[test]
fn moving_checks_positions_and_ids() {
  let mut f = fixture();
  assert!(matches!(
    f.document.move_step(f.sketch, 9),
    Err(DocumentError::BadPosition { index: 9, len: 5 })
  ));
  assert!(matches!(
    f.document.move_step(StepId(99), 0),
    Err(DocumentError::UnknownStep(_))
  ));
  f.document
    .move_step(f.mover, f.document.step_index(f.mover).unwrap())
    .unwrap();
}

#[test]
fn a_dependent_chain_moves_in_a_valid_order() {
  let mut f = fixture();
  f.document.move_step(f.sketch_two, 0).unwrap();
  f.document.move_step(f.extrude_two, 1).unwrap();
  assert_eq!(order(&f.document)[..2], [f.sketch_two, f.extrude_two]);
  assert_valid(&f.document);
}

#[test]
fn dependents_lists_steps_that_use_a_step_or_its_bodies() {
  let f = fixture();
  assert_eq!(f.document.dependents(f.sketch).unwrap(), [f.extrude]);
  assert_eq!(f.document.dependents(f.extrude).unwrap(), [f.mover]);
  assert_eq!(f.document.dependents(f.extrude_two).unwrap(), []);
  assert!(f.document.dependents(StepId(99)).is_err());
}

#[test]
fn deleting_a_step_without_dependents_is_plain() {
  let mut f = fixture();
  assert!(f.document.delete_step(f.extrude_two).unwrap().is_empty());
  assert_eq!(f.document.timeline().len(), 4);
  assert_valid(&f.document);
}

#[test]
fn deleting_a_step_flags_its_dependents() {
  let mut f = fixture();
  let flagged = f.document.delete_step(f.sketch).unwrap();
  assert_eq!(flagged, [f.extrude]);
  assert_eq!(
    f.document.step(f.extrude).unwrap().state,
    StepState::Error("depends on deleted step 'Sketch'".into())
  );
  assert_eq!(f.document.step(f.mover).unwrap().state, StepState::Ok);
  assert!(f.document.step(f.sketch).is_none());
  assert_valid(&f.document);
}

#[test]
fn deleting_a_step_removes_its_bodies_and_flags_their_users() {
  let mut f = fixture();
  let flagged = f.document.delete_step(f.extrude).unwrap();
  assert_eq!(flagged, [f.mover]);
  assert!(f.document.bodies().is_empty());
  assert!(f.document.step(f.mover).unwrap().state.is_flagged_deleted());
  assert_valid(&f.document);
}

#[test]
fn deleting_an_unknown_step_changes_nothing() {
  let mut f = fixture();
  let snapshot = f.document.clone();
  assert!(matches!(
    f.document.delete_step(StepId(99)),
    Err(DocumentError::UnknownStep(_))
  ));
  assert_eq!(f.document, snapshot);
}

#[test]
fn deleting_the_marker_step_moves_the_marker_back() {
  let mut f = fixture();
  f.document.set_rollback(Some(f.extrude)).unwrap();
  f.document.delete_step(f.extrude).unwrap();
  assert_eq!(f.document.rollback(), Some(f.sketch));
  f.document.set_rollback(Some(f.sketch)).unwrap();
  f.document.delete_step(f.sketch).unwrap();
  assert_eq!(f.document.rollback(), None);
  assert_valid(&f.document);
}

#[test]
fn a_flagged_step_can_be_deleted_and_dependents_chain() {
  let mut f = fixture();
  f.document.delete_step(f.sketch).unwrap();
  let flagged = f.document.delete_step(f.extrude).unwrap();
  assert_eq!(flagged, [f.mover]);
  assert_valid(&f.document);
}

#[test]
fn flagging_is_tolerated_only_for_the_flag_itself() {
  let mut f = fixture();
  f.document.delete_step(f.sketch).unwrap();
  let other = f
    .document
    .set_step_state(f.extrude, StepState::Error("some failure".into()));
  assert!(other.is_err(), "an ordinary state does not excuse a dangling reference");
  assert!(f.document.step(f.extrude).unwrap().state.is_flagged_deleted());
}

#[test]
fn applying_states_is_atomic() {
  let mut f = fixture();
  let snapshot = f.document.clone();
  let states = [
    (f.extrude, StepState::Error("boom".into())),
    (StepId(99), StepState::Ok),
  ];
  assert!(f.document.apply_states(&states).is_err());
  let too_long = [(f.extrude, StepState::Error("x".repeat(5000)))];
  assert!(f.document.apply_states(&too_long).is_err());
  assert_eq!(f.document, snapshot);
  f.document.apply_states(&states[..1]).unwrap();
  assert_eq!(
    f.document.step(f.extrude).unwrap().state,
    StepState::Error("boom".into())
  );
  assert_valid(&f.document);
}

#[test]
fn applying_states_keeps_a_flag_while_the_reference_is_missing() {
  let mut f = fixture();
  f.document.delete_step(f.sketch).unwrap();
  f.document
    .apply_states(&[(f.extrude, StepState::Stale), (f.mover, StepState::Stale)])
    .unwrap();
  assert!(f.document.step(f.extrude).unwrap().state.is_flagged_deleted());
  assert_eq!(f.document.step(f.mover).unwrap().state, StepState::Stale);
  assert_valid(&f.document);
}

#[test]
fn applying_states_shares_unchanged_steps() {
  let mut f = fixture();
  let before = f.document.clone();
  f.document.apply_states(&[(f.extrude, StepState::Ok)]).unwrap();
  assert!(Arc::ptr_eq(&before.timeline()[1], &f.document.timeline()[1]));
}

#[test]
fn a_rebuild_stores_its_states_and_a_cancelled_one_does_not() {
  let mut plate = plate();
  let engine = Engine::new();
  plate.document.set_step_state(plate.extrude, StepState::Stale).unwrap();
  let model = rebuild(&engine, &plate.document);
  assert!(plate.document.apply_model(&model).unwrap());
  assert!(plate.document.timeline().iter().all(|step| step.state == StepState::Ok));
  plate.document.set_suppressed(plate.extrude, true).unwrap();
  let stale_then = plate.document.clone();
  let cancelled = AtomicBool::new(true);
  let model = engine.rebuild_blocking(Arc::new(plate.document.clone()), &cancelled, &mut |_| {});
  assert!(model.is_cancelled());
  assert!(!plate.document.apply_model(&model).unwrap());
  assert_eq!(plate.document, stale_then);
}

#[test]
fn a_rebuild_reports_a_deleted_dependency_and_the_flag_survives_it() {
  let mut plate = plate();
  plate.document.delete_step(plate.sketch).unwrap();
  let model = rebuild(&Engine::new(), &plate.document);
  assert!(plate.document.apply_model(&model).unwrap());
  assert!(plate.document.step(plate.extrude).unwrap().state.is_flagged_deleted());
  assert_valid(&plate.document);
}

#[test]
fn a_flagged_step_can_be_suppressed_and_a_suppressed_one_keeps_its_state_on_delete() {
  let mut f = fixture();
  f.document.delete_step(f.sketch).unwrap();
  f.document.set_suppressed(f.extrude, true).unwrap();
  assert_eq!(f.document.step(f.extrude).unwrap().state, StepState::Suppressed);
  assert_valid(&f.document);
  assert!(
    f.document.set_suppressed(f.extrude, false).is_err(),
    "it cannot come back while the reference is missing"
  );
  let mut g = fixture();
  g.document.set_suppressed(g.extrude, true).unwrap();
  assert_eq!(g.document.delete_step(g.sketch).unwrap(), [g.extrude]);
  assert_eq!(g.document.step(g.extrude).unwrap().state, StepState::Suppressed);
  assert_valid(&g.document);
}

#[test]
fn an_already_flagged_step_keeps_its_first_flag() {
  let mut f = fixture();
  f.document.delete_step(f.sketch_two).unwrap();
  let first = f.document.step(f.extrude_two).unwrap().state.clone();
  let mut g = fixture();
  g.document.rename_step(g.sketch, "First".into()).unwrap();
  g.document.delete_step(g.sketch).unwrap();
  let flag = g.document.step(g.extrude).unwrap().state.clone();
  g.document.delete_step(g.extrude).unwrap();
  assert!(g.document.step(g.mover).unwrap().state.is_flagged_deleted());
  assert!(flag.is_flagged_deleted() && first.is_flagged_deleted());
  let mut h = fixture();
  h.document.delete_step(h.extrude).unwrap();
  let moved_flag = h.document.step(h.mover).unwrap().state.clone();
  h.document.delete_step(h.sketch).unwrap();
  assert_eq!(h.document.step(h.mover).unwrap().state, moved_flag);
}

fn edited(document: &Document, change: impl FnOnce(&mut Value)) -> Result<Document, DocumentError> {
  let mut value: Value = serde_json::from_str(&to_json(document).unwrap()).unwrap();
  change(&mut value["document"]);
  from_json(&value.to_string())
}

fn flag(document: &mut Value, index: usize) {
  document["timeline"][index]["state"] = json!({ "state": "error", "message": "depends on deleted step 'x'" });
}

#[test]
fn flagged_steps_with_bad_references_load_and_fail_in_the_rebuild() {
  let f = fixture();
  type Change = fn(&mut Value);
  let cases: [(usize, Change); 4] = [
    (1, |d| d["timeline"][1]["kind"]["profiles"][0]["sketch"] = json!(3)),
    (4, |d| d["timeline"][4]["kind"]["profiles"][0]["sketch"] = json!(99)),
    (4, |d| d["timeline"][4]["kind"]["profiles"][0]["sketch"] = json!(2)),
    (3, |d| d["timeline"][3]["kind"]["bodies"][0] = json!(99)),
  ];
  for (index, change) in cases {
    assert!(
      edited(&f.document, change).is_err(),
      "case {index} is refused when not flagged"
    );
    let document = edited(&f.document, |d| {
      change(d);
      flag(d, index);
    })
    .unwrap_or_else(|error| panic!("case {index}: {error}"));
    let model = rebuild(&Engine::new(), &document);
    // The sample sketch has no profile 7, so steps after the first extrude are Stale rather than Failed.
    let status = &model.reports()[index].status;
    assert!(
      matches!(status, StepStatus::Failed(_) | StepStatus::Stale),
      "case {index}: {status:?}"
    );
  }
}

#[test]
fn a_flagged_imported_step_must_still_own_its_body() {
  let mut document = Document::new();
  let (_, first) = document.add_imported_step(None, "a.step".into()).unwrap();
  let (_, second) = document.add_imported_step(None, "b.step".into()).unwrap();
  let flagged = |body: u64| {
    edited(&document, |d| {
      d["timeline"][0]["kind"]["body"] = json!(body);
      flag(d, 0);
    })
  };
  assert!(flagged(first.0).is_ok());
  assert!(flagged(second.0).is_err(), "another step's body");
  assert!(flagged(99).is_err(), "a missing body");
}

#[test]
fn applying_states_keeps_a_suppressed_step_with_dangling_references_valid() {
  let mut f = fixture();
  f.document.delete_step(f.sketch).unwrap();
  f.document.set_suppressed(f.extrude, true).unwrap();
  f.document.apply_states(&[(f.extrude, StepState::Ok)]).unwrap();
  assert_eq!(f.document.step(f.extrude).unwrap().state, StepState::Suppressed);
  assert_valid(&f.document);
}
