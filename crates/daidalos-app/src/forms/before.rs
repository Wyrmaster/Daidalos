//! The model as it stood just before an edited step (FR-26): the handles of Move, Scale and the patterns sit at the bodies
//! the step works on, which are the bodies before it, not the ones it leaves behind. The document is the form's own
//! (it does not change while the dialog is open), so the result cannot go stale; one rebuild runs when the dialog opens
//! and the engine fork reuses the cached steps, so nothing is rebuilt per mouse move.

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{Document, StepId, StepState};

use super::preview::{PreviewBackend, PreviewJob};

/// The document cut to what comes before `edited`, and the step the cut ends on: the nearest earlier step that is not
/// suppressed, and not later than the rollback marker. `None` when no such step exists (the first step is edited, or
/// every step before it is suppressed): there are no bodies before it.
pub fn document_before(document: &Document, edited: StepId) -> Option<(Arc<Document>, StepId)> {
  let last = document.step_index(edited)?.checked_sub(1)?;
  let marker = document.rollback().and_then(|id| document.step_index(id));
  let last = marker.map_or(last, |marker| marker.min(last));
  let target = document
    .timeline()
    .get(..=last)?
    .iter()
    .rev()
    .find(|step| step.state != StepState::Suppressed)?
    .id;
  let mut cut = document.clone();
  cut.set_rollback(Some(target)).ok()?;
  Some((Arc::new(cut), target))
}

/// Starts the rebuild of the model before `edited`; `None` when there is nothing before it. Its result is the base model of
/// the dialog (the result has no model when an earlier step fails).
pub fn start(document: &Document, edited: StepId, backend: &Rc<dyn PreviewBackend>) -> Option<Box<dyn PreviewJob>> {
  let (cut, target) = document_before(document, edited)?;
  Some(backend.start(cut, target))
}
