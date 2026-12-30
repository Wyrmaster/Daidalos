//! The solid bodies a step made: listing them and removing them when a feature stops making a new body (a feature
//! dialog that changes "New body" to "Join" in one edit).

use super::Document;
use super::body::BodyKind;
use super::error::{DocumentError, DocumentResult};
use super::ids::{BodyId, StepId};

/// The bodies of a step without repeats, in the order of their first mention: a body listed twice is processed once.
pub fn unique_bodies(bodies: &[BodyId]) -> Vec<BodyId> {
  let mut seen = std::collections::BTreeSet::new();
  bodies.iter().copied().filter(|body| seen.insert(*body)).collect()
}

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

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unique_bodies_keeps_the_first_mention_in_order() {
    let ids = [BodyId(3), BodyId(1), BodyId(3), BodyId(2), BodyId(1)];
    assert_eq!(unique_bodies(&ids), vec![BodyId(3), BodyId(1), BodyId(2)]);
    assert!(unique_bodies(&[]).is_empty());
  }
}
