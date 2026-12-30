//! Timeline operations: suppress, reorder, delete with flagging and storing the states of a rebuild.
//!
//! Every operation is atomic (the document is unchanged when it returns an error) and leaves the document valid. The
//! rollback marker and renaming live in `mod.rs` next to the other edit methods.

use std::collections::{BTreeMap, BTreeSet};

use super::Document;
use super::body::BodyKind;
use super::error::{DocumentError, DocumentResult};
use super::ids::StepId;
use super::step::{DELETED_DEPENDENCY, Step, StepState};
use super::validate::{BodyCreators, body_creators, check_references, check_state};
use crate::rebuild::Model;

impl Document {
  /// The steps a step needs: the steps it refers to and the creators of the bodies it uses.
  fn needs(step: &Step, creators: &BodyCreators) -> BTreeSet<StepId> {
    let references = step.kind.references();
    let mut needs: BTreeSet<StepId> = references.steps.iter().map(|(id, _)| *id).collect();
    needs.extend(
      references
        .bodies
        .iter()
        .filter_map(|body| creators.get(body).copied().flatten()),
    );
    needs
  }

  /// The steps that depend on a step (they refer to it or to a body it created), in timeline order.
  pub fn dependents(&self, id: StepId) -> DocumentResult<Vec<StepId>> {
    let index = self.step_index(id).ok_or(DocumentError::UnknownStep(id))?;
    let creators = body_creators(&self.bodies);
    Ok(
      self.timeline[index + 1..]
        .iter()
        .filter(|step| Self::needs(step, &creators).contains(&id))
        .map(|step| step.id)
        .collect(),
    )
  }

  /// Suppresses a step (the rebuild skips it) or brings it back. A step that comes back is stale until the next
  /// rebuild. Suppressing a step others depend on is allowed; the rebuild reports those steps as failed. Doing either
  /// twice changes nothing.
  pub fn set_suppressed(&mut self, id: StepId, suppressed: bool) -> DocumentResult<()> {
    let currently = self.step(id).ok_or(DocumentError::UnknownStep(id))?.state == StepState::Suppressed;
    match (suppressed, currently) {
      (true, false) => self.set_step_state(id, StepState::Suppressed),
      (false, true) => self.set_step_state(id, StepState::Stale),
      _ => Ok(()),
    }
  }

  /// Moves a step so that it ends up at position `to` (0 is the first). A step cannot move before a step it depends
  /// on, nor after a step that depends on it; the error names the step in the way. Parameters are global, so they
  /// never block. The rollback marker stays on its step, so moving a step across the marker changes whether that
  /// step is rolled back.
  pub fn move_step(&mut self, id: StepId, to: usize) -> DocumentResult<()> {
    let from = self.step_index(id).ok_or(DocumentError::UnknownStep(id))?;
    if to >= self.timeline.len() {
      return Err(DocumentError::BadPosition {
        index: to,
        len: self.timeline.len(),
      });
    }
    if let Some(blocker) = self.move_blocker(from, to) {
      return Err(DocumentError::MoveBlocked {
        step: id,
        message: blocker,
      });
    }
    let step = self.timeline.remove(from);
    self.timeline.insert(to, step);
    Ok(())
  }

  fn move_blocker(&self, from: usize, to: usize) -> Option<String> {
    let moved = &self.timeline[from];
    let creators = body_creators(&self.bodies);
    if to < from {
      let needs = Self::needs(moved, &creators);
      let passed = &self.timeline[to..from];
      return passed.iter().find(|step| needs.contains(&step.id)).map(|step| {
        format!(
          "it depends on '{}' (step {}), which would come after it",
          step.name, step.id
        )
      });
    }
    self.timeline[from + 1..=to]
      .iter()
      .find(|step| Self::needs(step, &creators).contains(&moved.id))
      .map(|step| {
        format!(
          "'{}' (step {}) depends on it and would come before it",
          step.name, step.id
        )
      })
  }

  /// Deletes a step, together with the bodies it created. Steps that depend on it stay in the timeline and are all
  /// returned. Every one except a suppressed or already flagged step is flagged: its state becomes
  /// `Error("depends on deleted step 'Name'")`. A suppressed dependent stays suppressed (and keeps its references to
  /// the deleted step, unmarked, so the caller should show the returned list); an already flagged one keeps its first
  /// flag. Such steps may keep references that no longer resolve until the user repairs or deletes them. A rollback
  /// marker on the deleted step moves to the step before it (or is cleared when it was the first).
  pub fn delete_step(&mut self, id: StepId) -> DocumentResult<Vec<StepId>> {
    let flagged = self.dependents(id)?;
    let index = self.step_index(id).ok_or(DocumentError::UnknownStep(id))?;
    let removed = self.timeline.remove(index);
    self
      .bodies
      .retain(|body| !matches!(body.kind, BodyKind::Solid { created_by } if created_by == id));
    self.prune_groups();
    if self.rollback == Some(id) {
      self.rollback = index.checked_sub(1).map(|previous| self.timeline[previous].id);
    }
    let message = format!("{DELETED_DEPENDENCY} '{}'", removed.name);
    for step in self.timeline.iter_mut().filter(|step| flagged.contains(&step.id)) {
      if step.state.may_have_dangling_references() {
        continue;
      }
      std::sync::Arc::make_mut(step).state = StepState::Error(message.clone());
    }
    Ok(flagged)
  }

  /// Stores the states a rebuild decided on (step id and state). Atomic: an unknown step or an over-long message
  /// refuses everything. A step flagged as depending on a deleted step, or suppressed, keeps that state while its
  /// references do not resolve; once they do, the rebuild's state replaces it.
  pub fn apply_states(&mut self, states: &[(StepId, StepState)]) -> DocumentResult<()> {
    let positions: BTreeMap<StepId, usize> = self
      .timeline
      .iter()
      .enumerate()
      .map(|(index, step)| (step.id, index))
      .collect();
    for (id, state) in states {
      positions.get(id).ok_or(DocumentError::UnknownStep(*id))?;
      check_state(state)?;
    }
    let pinned = self.unresolved_exempt();
    for (id, state) in states {
      let step = &mut self.timeline[positions[id]];
      if step.state != *state && !pinned.contains(id) {
        std::sync::Arc::make_mut(step).state = state.clone();
      }
    }
    Ok(())
  }

  /// Stores the states of a finished rebuild in the document. Returns `false` and changes nothing when the rebuild
  /// was cancelled (its states are incomplete). The caller must pass the model of this very document (the UI
  /// ignores models of another document or of an older edit); step ids not in the document are an error.
  pub fn apply_model(&mut self, model: &Model) -> DocumentResult<bool> {
    if model.is_cancelled() {
      return Ok(false);
    }
    self.apply_states(&model.document_states())?;
    Ok(true)
  }

  /// The flagged or suppressed steps whose references still do not resolve; their state must not change.
  fn unresolved_exempt(&self) -> BTreeSet<StepId> {
    let bodies = body_creators(&self.bodies);
    let mut earlier = BTreeMap::new();
    let mut pinned = BTreeSet::new();
    for step in &self.timeline {
      if step.state.may_have_dangling_references() && check_references(step, &earlier, &bodies).is_err() {
        pinned.insert(step.id);
      }
      earlier.insert(step.id, &step.kind);
    }
    pinned
  }
}
