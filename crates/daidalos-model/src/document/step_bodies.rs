//! The solid bodies a step made: listing them and removing them when a feature stops making a new body (a feature
//! dialog that changes "New body" to "Join" in one edit).

use super::Document;
use super::body::BodyKind;
use super::error::{DocumentError, DocumentResult};
use super::ids::{BodyId, StepId};

impl Document {
  /// The solid bodies `step` made, in the order of the records.
  pub fn bodies_created_by(&self, step: StepId) -> Vec<BodyId> {
    self
      .bodies()
      .iter()
      .filter(|body| matches!(body.kind, BodyKind::Solid { created_by } if created_by == step))
      .map(|body| body.id)
      .collect()
  }

  /// Removes the solid bodies `step` made and returns them. Refused, with nothing changed, when another step uses one
  /// of them (`DocumentError::BodyInUse`): such a feature cannot stop making its body without breaking that step.
  pub fn remove_bodies_created_by(&mut self, step: StepId) -> DocumentResult<Vec<BodyId>> {
    if self.step_index(step).is_none() {
      return Err(DocumentError::UnknownStep(step));
    }
    let made = self.bodies_created_by(step);
    for body in &made {
      if let Some(user) = self.body_users(*body).into_iter().find(|user| *user != step) {
        return Err(DocumentError::BodyInUse { body: *body, user });
      }
    }
    self.bodies.retain(|body| !made.contains(&body.id));
    self.prune_groups();
    Ok(made)
  }
}
