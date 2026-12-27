//! The working state of one step: the bodies so far, what earlier steps left, and the kernel guard.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use daidalos_kernel::{Kernel, Shape, StepReply};

use super::assets::AssetSource;
use super::error::{StepError, StepResult};
use super::meshes::{MeshProblem, MeshSet};
use super::model::{BodySet, Datum, SketchOutput, StepOutput, ToolRecord};
use super::params::Evaluator;
use crate::document::{BodyId, Document, StepId};

/// Everything a step needs while it runs. The kernel lock is held by the caller for the whole step and never given
/// to anything that calls back into the application.
pub struct Exec<'a> {
  /// The kernel (the lock guard of the caller).
  pub kernel: &'a Kernel,
  /// The document being rebuilt.
  pub document: &'a Document,
  /// The parameter values.
  pub eval: &'a Evaluator,
  /// Embedded files, when the caller has them.
  pub assets: Option<&'a dyn AssetSource>,
  cancel: &'a AtomicBool,
  earlier: &'a [Arc<StepOutput>],
  index_of: &'a HashMap<StepId, usize>,
  produced: &'a [BodyId],
  mesh_problems: &'a [MeshProblem],
  next_new: usize,
  /// The bodies: the result of the step before at first, then what this step changes.
  pub bodies: BodySet,
  /// The mesh bodies (reference only: only move and scale steps change them).
  pub meshes: MeshSet,
  /// The plane, axis or sketch this step makes.
  pub datum: Datum,
  /// The tool of this step, when it is a feature.
  pub tool: Option<ToolRecord>,
  /// Warnings for the user.
  pub warnings: Vec<String>,
  /// The worker's reply for an imported step, read before the lock was taken.
  pub prefetched: Option<StepResult<StepReply>>,
}

/// What an [`Exec`] is made from.
pub struct ExecInputs<'a> {
  /// The kernel guard.
  pub kernel: &'a Kernel,
  /// The document.
  pub document: &'a Document,
  /// The parameter values.
  pub eval: &'a Evaluator,
  /// Embedded files.
  pub assets: Option<&'a dyn AssetSource>,
  /// The cancel flag.
  pub cancel: &'a AtomicBool,
  /// The outputs of the steps before this one.
  pub earlier: &'a [Arc<StepOutput>],
  /// Position of every step in the timeline.
  pub index_of: &'a HashMap<StepId, usize>,
  /// The bodies the document says this step creates, in order.
  pub produced: &'a [BodyId],
  /// The mesh bodies that could not be loaded.
  pub mesh_problems: &'a [MeshProblem],
  /// The worker's reply for an imported step.
  pub prefetched: Option<StepResult<StepReply>>,
}

impl<'a> Exec<'a> {
  /// Starts a step from the bodies the step before left.
  pub fn new(inputs: ExecInputs<'a>, bodies: BodySet, meshes: MeshSet) -> Self {
    Self {
      kernel: inputs.kernel,
      document: inputs.document,
      eval: inputs.eval,
      assets: inputs.assets,
      cancel: inputs.cancel,
      earlier: inputs.earlier,
      index_of: inputs.index_of,
      produced: inputs.produced,
      mesh_problems: inputs.mesh_problems,
      next_new: 0,
      bodies,
      meshes,
      datum: Datum::None,
      tool: None,
      warnings: Vec::new(),
      prefetched: inputs.prefetched,
    }
  }

  /// What the step made.
  pub fn into_output(self) -> StepOutput {
    StepOutput {
      bodies: self.bodies,
      meshes: self.meshes,
      datum: self.datum,
      tool: self.tool,
      warnings: self.warnings,
    }
  }

  /// Fails with [`StepError::Cancelled`] when the caller asked to stop.
  pub fn check_cancel(&self) -> StepResult<()> {
    if self.cancel.load(Ordering::Relaxed) {
      Err(StepError::Cancelled)
    } else {
      Ok(())
    }
  }

  /// The next body this step creates (the document lists them; a step that makes a body without a record fails).
  pub fn new_body_id(&mut self) -> StepResult<BodyId> {
    let id = self.produced.get(self.next_new).copied().ok_or_else(|| {
      StepError::failed("the step makes a new body but the document has no body for it (add one to the step)")
    })?;
    self.next_new += 1;
    Ok(id)
  }

  /// The name of a body for messages.
  pub fn body_name(&self, id: BodyId) -> String {
    self
      .document
      .body(id)
      .map_or_else(|| format!("body {id}"), |body| format!("'{}'", body.name))
  }

  /// The current shape of a body.
  pub fn body_shape(&self, id: BodyId) -> StepResult<Arc<Shape>> {
    self.bodies.get(&id).cloned().ok_or_else(|| {
      if self.meshes.contains_key(&id) {
        return StepError::failed(format!(
          "{} is an imported mesh; only move and scale work on mesh bodies",
          self.body_name(id)
        ));
      }
      if let Some(problem) = self.mesh_problems.iter().find(|problem| problem.body == id) {
        return StepError::failed(format!(
          "{} could not be loaded: {}",
          self.body_name(id),
          problem.message
        ));
      }
      StepError::failed(format!(
        "{} does not exist at this point of the timeline",
        self.body_name(id)
      ))
    })
  }

  /// Replaces or adds a body.
  pub fn set_body(&mut self, id: BodyId, shape: Shape) {
    self.bodies.insert(id, Arc::new(shape));
  }

  /// What an earlier step left.
  pub fn output_of(&self, step: StepId) -> StepResult<&StepOutput> {
    self
      .index_of
      .get(&step)
      .and_then(|&index| self.earlier.get(index))
      .map(Arc::as_ref)
      .ok_or_else(|| StepError::failed(format!("step {step} has no result at this point")))
  }

  /// The name of a step for messages.
  pub fn step_name(&self, id: StepId) -> String {
    self
      .document
      .step(id)
      .map_or_else(|| format!("step {id}"), |step| format!("'{}'", step.name))
  }

  /// The solved sketch of an earlier sketch step.
  pub fn sketch_of(&self, step: StepId) -> StepResult<Arc<SketchOutput>> {
    match &self.output_of(step)?.datum {
      Datum::Sketch(output) => Ok(Arc::clone(output)),
      _ => Err(StepError::failed(format!(
        "sketch {} is suppressed or has no result",
        self.step_name(step)
      ))),
    }
  }

  /// Adds a warning shown with the step.
  pub fn warn(&mut self, message: impl Into<String>) {
    self.warnings.push(message.into());
  }
}
