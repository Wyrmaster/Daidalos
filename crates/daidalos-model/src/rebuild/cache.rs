//! The per-step cache of a rebuild. Entry `i` is valid when the step at position `i` is the same step, the bodies it
//! creates are the same, every parameter it read still has the value it had, and entry `i - 1` is valid. The last
//! condition is what makes a change invalidate everything after it: a step works on the bodies the one before left.

use std::sync::Arc;

use super::meshes::{MeshKey, MeshSeed};
use super::model::StepOutput;
use super::params::Evaluator;
use crate::document::{BodyId, Step, StepState};
use crate::expr::NameValue;

/// How a step ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
  /// Built (or suppressed: the output then passes the bodies of the step before through).
  Built,
  /// Failed with this message.
  Failed(String),
}

/// What is remembered about one step.
#[derive(Debug, Clone)]
pub struct CacheEntry {
  /// The step as it was built.
  pub step: Arc<Step>,
  /// The bodies the document said the step creates.
  pub produced: Vec<BodyId>,
  /// The parameters the step read, with their values.
  pub used: Vec<(String, NameValue)>,
  /// How it ended.
  pub outcome: Outcome,
}

/// The entries and the outputs of the steps, side by side (so the outputs are a slice for the steps that follow).
#[derive(Debug, Default, Clone)]
pub struct Cache {
  /// One per step walked.
  pub entries: Vec<CacheEntry>,
  /// The output of each entry (empty for a failed step).
  pub outputs: Vec<Arc<StepOutput>>,
  /// The mesh bodies the entries were built with, and the records they were loaded from.
  pub seed: Option<(MeshKey, Arc<MeshSeed>)>,
}

impl Cache {
  /// Forgets everything.
  pub fn clear(&mut self) {
    self.entries.clear();
    self.outputs.clear();
    self.seed = None;
  }

  /// Keeps the first `len` entries.
  pub fn truncate(&mut self, len: usize) {
    self.entries.truncate(len);
    self.outputs.truncate(len);
  }

  /// Adds the entry for the next step.
  pub fn push(&mut self, entry: CacheEntry, output: StepOutput) {
    self.entries.push(entry);
    self.outputs.push(Arc::new(output));
  }
}

/// Whether the user switched the step off.
pub fn is_suppressed(step: &Step) -> bool {
  step.state == StepState::Suppressed
}

/// The same step as far as a rebuild cares: what it does and whether it is suppressed. Its name and the state the
/// last rebuild stored in it do not matter.
fn same_step(a: &Arc<Step>, b: &Arc<Step>) -> bool {
  Arc::ptr_eq(a, b) || (a.id == b.id && a.kind == b.kind && is_suppressed(a) == is_suppressed(b))
}

impl CacheEntry {
  /// Whether the entry can stand in for building `step` again.
  pub fn is_valid(&self, step: &Arc<Step>, produced: &[BodyId], eval: &Evaluator) -> bool {
    let unchanged = same_step(&self.step, step) && self.produced == produced;
    unchanged && self.used.iter().all(|(name, value)| eval.lookup(name) == *value)
  }
}
