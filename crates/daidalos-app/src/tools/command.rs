//! Commands: how a tool changes the document. A command is a name and a closure on the document; it runs through
//! `Session::edit`, so it is one undo step however many things it changes, and it is atomic: when the closure fails the
//! document is the one it was before (the history works on a copy and commits on success). A rebuild follows.

use daidalos_model::document::{Document, StepId};

use crate::session::{EditResult, Session};

type Change = Box<dyn FnOnce(&mut Document) -> EditResult<Option<StepId>>>;

/// A change of the document with the name shown for undo ("Extrude", "Edit Extrude").
pub struct Command {
  label: String,
  change: Change,
}

impl Command {
  /// The closure may change as much as it likes (several steps and bodies); it returns the step it made or edited.
  pub fn new(
    label: impl Into<String>,
    change: impl FnOnce(&mut Document) -> EditResult<Option<StepId>> + 'static,
  ) -> Self {
    Self {
      label: label.into(),
      change: Box::new(change),
    }
  }

  pub fn label(&self) -> &str {
    &self.label
  }

  /// Runs the command on a document (the host of the tests has no session).
  #[cfg(test)]
  pub fn run_on(self, document: &mut Document) -> EditResult<Option<StepId>> {
    (self.change)(document)
  }

  /// Executes the command on the session: one undo entry, or an error and an unchanged document.
  pub fn execute(self, session: &Session) -> EditResult<Option<StepId>> {
    session.edit(self.label, self.change)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::session::EditError;
  use daidalos_model::document::{Expression, Extent, ExtrudeStep, Operation, StepKind};

  fn step() -> StepKind {
    StepKind::Extrude(ExtrudeStep {
      profiles: Vec::new(),
      extent: Extent::Distance {
        distance: Expression::new("5 mm").unwrap(),
      },
      symmetric: false,
      reverse: false,
      operation: Operation::NewBody,
    })
  }

  #[test]
  fn a_command_is_one_undo_entry_even_when_it_changes_several_things() {
    let session = Session::new();
    let command = Command::new("Two steps", |document| {
      document.add_step(Some("A".into()), step())?;
      let second = document.add_step(Some("B".into()), step())?;
      Ok(Some(second))
    });
    let made = command.execute(&session).unwrap();
    assert!(made.is_some());
    assert_eq!(session.document().timeline().len(), 2);
    assert_eq!(session.undo_label().as_deref(), Some("Two steps"));
    session.undo();
    assert!(session.document().timeline().is_empty());
    assert!(!session.can_undo());
  }

  #[test]
  fn a_failing_command_leaves_the_document_and_the_history_alone() {
    let session = Session::new();
    let before = session.document();
    let command = Command::new("Half done", |document| {
      document.add_step(Some("A".into()), step())?;
      Err(EditError("no good".into()))
    });
    let error = command.execute(&session).unwrap_err();
    assert_eq!(error.0, "no good");
    assert!(std::sync::Arc::ptr_eq(&before, &session.document()));
    assert!(!session.can_undo());
    assert!(!session.is_dirty());
  }

  #[test]
  fn the_label_is_kept() {
    assert_eq!(Command::new("Extrude", |_| Ok(None)).label(), "Extrude");
  }
}
