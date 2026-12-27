//! The bodies a step made: listed, and removed when a feature stops making a new body.

use super::rebuild_support::*;
use crate::document::{Document, DocumentError, MoveStep, StepKind};

fn move_step(body: crate::document::BodyId) -> StepKind {
  StepKind::Move(MoveStep {
    bodies: vec![body],
    translation: [expr("1 mm"), expr("0 mm"), expr("0 mm")],
    rotation: None,
    copy: false,
  })
}

#[test]
fn the_bodies_of_a_step_are_listed_and_can_be_removed() {
  let mut plate = plate();
  assert_eq!(plate.document.bodies_created_by(plate.extrude), vec![plate.body]);
  assert!(plate.document.bodies_created_by(plate.sketch).is_empty());
  let removed = plate.document.remove_bodies_created_by(plate.extrude).unwrap();
  assert_eq!(removed, vec![plate.body]);
  assert!(plate.document.bodies().is_empty());
  assert_eq!(plate.document.remove_bodies_created_by(plate.extrude).unwrap(), vec![]);
  plate.document.validate().unwrap();
}

#[test]
fn a_body_that_a_later_step_uses_is_not_removed() {
  let mut plate = plate();
  plate.document.add_step(None, move_step(plate.body)).unwrap();
  let before = plate.document.clone();
  let error = plate.document.remove_bodies_created_by(plate.extrude).unwrap_err();
  assert!(
    matches!(error, DocumentError::BodyInUse { body, .. } if body == plate.body),
    "{error}"
  );
  assert_eq!(plate.document.bodies(), before.bodies(), "nothing changed");
}

#[test]
fn an_unknown_step_is_refused() {
  let mut document = Document::new();
  assert!(matches!(
    document.remove_bodies_created_by(crate::document::StepId(9)),
    Err(DocumentError::UnknownStep(_))
  ));
}
