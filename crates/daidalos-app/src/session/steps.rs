//! The timeline edits of a session: the rollback marker and reordering. Both are undoable document edits (one entry
//! each) that start a rebuild.

use daidalos_model::document::{Document, StepId};

use super::{EditError, EditResult, Session};

impl Session {
  /// The step the rollback marker sits on (the last step that counts); `None` while the model is not rolled back.
  pub fn rollback(&self) -> Option<StepId> {
    self.document().rollback()
  }

  /// Moves the rollback marker onto `marker`, or to the end of the timeline with `None`. Putting it where it is (or on the last
  /// step, which is the end) changes nothing and makes no undo entry.
  pub fn set_rollback(&self, marker: Option<StepId>) -> EditResult<()> {
    let document = self.document();
    // The marker on the last step is the marker at the end.
    let last = document.timeline().last().map(|step| step.id);
    let normal = |marker: Option<StepId>| marker.filter(|id| Some(*id) != last);
    if normal(document.rollback()) == normal(marker) {
      return Ok(());
    }
    let marker = normal(marker);
    let label = match marker.and_then(|id| document.step(id)) {
      Some(step) => format!("Roll back to '{}'", step.name),
      None => "Roll forward to the end".to_string(),
    };
    self.edit(label, |document| document.set_rollback(marker).map_err(EditError::from))
  }

  /// Why `id` cannot be moved to position `to`, or `Ok` when it can. Nothing changes.
  pub fn check_move(&self, id: StepId, to: usize) -> Result<(), String> {
    Document::clone(&self.document())
      .move_step(id, to)
      .map_err(|error| error.to_string())
  }

  /// Moves a step so that it ends up at position `to` (see `Document::move_step` for what blocks it). Moving it where
  /// it is changes nothing.
  pub fn move_step(&self, id: StepId, to: usize) -> EditResult<()> {
    let document = self.document();
    let step = document
      .step(id)
      .ok_or_else(|| EditError(format!("step {id} does not exist")))?;
    if document.step_index(id) == Some(to) {
      return Ok(());
    }
    let label = format!("Move '{}'", step.name);
    self.edit(label, |document| document.move_step(id, to).map_err(EditError::from))
  }
}
