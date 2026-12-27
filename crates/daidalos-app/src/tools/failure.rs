//! AC-4.10: a feature that fails to build is kept in the timeline with its error and the model stays usable. After a
//! command made or edited a step, the application waits for the rebuild that includes it and, when the step failed,
//! says so in a toast with the kernel's message. The step's error stays on the step (the session stores it).

use std::cell::Cell;
use std::sync::Arc;

use daidalos_model::document::StepId;
use daidalos_model::rebuild::{Model, StepStatus};

/// What to tell the user about `step` in `model`; `None` when it was built (or is not in the model).
pub fn failure_message(model: &Model, step: StepId) -> Option<String> {
  let report = model.report(step)?;
  let StepStatus::Failed(message) = &report.status else {
    return None;
  };
  let name = model
    .document()
    .step(step)
    .map_or_else(String::new, |step| step.name.clone());
  Some(format!("'{name}' failed: {message}"))
}

/// Remembers the step a command made and the model that existed before it.
#[derive(Default)]
pub struct FailureWatcher {
  pending: Cell<Option<(StepId, usize)>>,
}

impl FailureWatcher {
  /// Starts waiting for the first model that is not `before`.
  pub fn watch(&self, step: StepId, before: Option<&Arc<Model>>) {
    self
      .pending
      .set(Some((step, before.map_or(0, |model| Arc::as_ptr(model) as usize))));
  }

  /// Looks at a new model; returns the message when it is the one that contains the failed step.
  pub fn check(&self, model: &Arc<Model>) -> Option<String> {
    let (step, before) = self.pending.get()?;
    if Arc::as_ptr(model) as usize == before {
      return None;
    }
    self.pending.set(None);
    failure_message(model, step)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::demo::build_demo;
  use daidalos_model::document::{Expression, Extent, StepKind};
  use daidalos_model::rebuild::Engine;
  use std::sync::atomic::AtomicBool;

  fn rebuilt_with_distance(text: &str) -> (Arc<Model>, StepId) {
    let model = build_demo("block").unwrap();
    let mut document = daidalos_model::document::Document::clone(model.document());
    let id = document
      .timeline()
      .iter()
      .find(|step| matches!(step.kind, StepKind::Extrude(_)))
      .unwrap()
      .id;
    document
      .edit_step(id, |step| {
        if let StepKind::Extrude(extrude) = &mut step.kind {
          extrude.extent = Extent::Distance {
            distance: Expression::new(text).unwrap(),
          };
        }
      })
      .unwrap();
    let rebuilt = Engine::new().rebuild_blocking(Arc::new(document), &AtomicBool::new(false), &mut |_| {});
    (rebuilt, id)
  }

  #[test]
  fn a_failed_step_is_named_with_the_kernel_message() {
    let (model, id) = rebuilt_with_distance("0 mm");
    let message = failure_message(&model, id).expect("a zero distance fails");
    assert!(message.starts_with("'Block extrude' failed: "), "{message}");
    assert!(!model.is_complete());
  }

  #[test]
  fn a_built_step_has_no_message() {
    let (model, id) = rebuilt_with_distance("7 mm");
    assert_eq!(failure_message(&model, id), None);
  }

  #[test]
  fn the_watcher_waits_for_a_newer_model_and_speaks_once() {
    let (old, id) = rebuilt_with_distance("7 mm");
    let (failed, _) = rebuilt_with_distance("0 mm");
    let watcher = FailureWatcher::default();
    watcher.watch(id, Some(&old));
    assert_eq!(watcher.check(&old), None, "the model from before the edit says nothing");
    let message = watcher.check(&failed);
    assert!(message.is_some_and(|text| text.contains("failed")));
    assert_eq!(watcher.check(&failed), None);
  }
}
