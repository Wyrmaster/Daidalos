//! Live preview of a form (pure core): after an edit, a debounced rebuild of a scratch copy of the document, shown
//! in the viewport instead of the real model. The newest edit supersedes older rebuilds, which are cancelled.
//! Nothing here touches the session or its history; the scratch document and the engine are the form's own.

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{Document, StepId};
use daidalos_model::rebuild::{Engine, Model, RebuildHandle, StepStatus};

/// The pause after the last edit before a preview rebuild starts.
pub const DEBOUNCE_MS: u64 = 150;

/// What a finished preview rebuild says.
#[derive(Clone, Debug)]
pub struct PreviewResult {
  /// The model to show, when the rebuild built one.
  pub model: Option<Arc<Model>>,
  /// Why the previewed step failed (a kernel error such as a self-intersection, or an error earlier in the timeline).
  pub error: Option<String>,
}

/// A running preview rebuild.
pub trait PreviewJob {
  /// The result when the rebuild is finished (once).
  fn poll(&mut self) -> Option<PreviewResult>;
  /// Asks the rebuild to stop; its result is never looked at.
  fn cancel(&mut self);
}

/// Starts preview rebuilds of scratch documents.
pub trait PreviewBackend {
  /// Rebuilds `document` off the calling thread; `step` is the step being previewed.
  fn start(&self, document: Arc<Document>, step: StepId) -> Box<dyn PreviewJob>;
}

/// Where a preview is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewStatus {
  /// No preview: the form is invalid or nothing was asked for yet.
  Idle,
  /// An edit was made; the rebuild starts when the pause is over.
  Pending,
  Running,
  /// The preview model is shown.
  Ready,
  /// The kernel (or an earlier step) refused; the message is shown in the form.
  Failed(String),
}

/// The preview rebuilds of one form.
pub struct PreviewController {
  backend: Rc<dyn PreviewBackend>,
  due: Option<u64>,
  job: Option<Box<dyn PreviewJob>>,
  status: PreviewStatus,
  model: Option<Arc<Model>>,
  started: u32,
  cancelled: u32,
}

impl PreviewController {
  pub fn new(backend: Rc<dyn PreviewBackend>) -> Self {
    Self {
      backend,
      due: None,
      job: None,
      status: PreviewStatus::Idle,
      model: None,
      started: 0,
      cancelled: 0,
    }
  }

  pub fn status(&self) -> &PreviewStatus {
    &self.status
  }

  /// The model of the last good preview.
  pub fn model(&self) -> Option<&Arc<Model>> {
    self.model.as_ref()
  }

  /// How many rebuilds were started and how many of them were superseded.
  pub fn counts(&self) -> (u32, u32) {
    (self.started, self.cancelled)
  }

  /// An edit at `now`: a running rebuild is superseded and a new one is due after the pause.
  pub fn edited(&mut self, now: u64) {
    self.stop_job();
    self.due = Some(now + DEBOUNCE_MS);
    self.status = PreviewStatus::Pending;
  }

  /// The form is invalid: no preview, the shown model goes away.
  pub fn invalid(&mut self) {
    self.stop_job();
    self.due = None;
    self.model = None;
    self.status = PreviewStatus::Idle;
  }

  /// Ends the preview (the form was closed).
  pub fn close(&mut self) {
    self.invalid();
  }

  fn stop_job(&mut self) {
    if let Some(mut job) = self.job.take() {
      job.cancel();
      self.cancelled += 1;
    }
  }

  /// Whether a rebuild is due at `now`; clears the due time.
  pub fn take_due(&mut self, now: u64) -> bool {
    if self.due.is_some_and(|due| due <= now) {
      self.due = None;
      true
    } else {
      false
    }
  }

  /// Starts the rebuild of `document` (the caller checked `take_due`).
  pub fn start(&mut self, document: Arc<Document>, step: StepId) {
    self.stop_job();
    self.job = Some(self.backend.start(document, step));
    self.started += 1;
    self.status = PreviewStatus::Running;
  }

  /// Takes the result of the running rebuild. Returns whether the status changed.
  pub fn poll(&mut self) -> bool {
    let Some(result) = self.job.as_mut().and_then(|job| job.poll()) else {
      return false;
    };
    self.job = None;
    match result {
      PreviewResult { error: Some(error), .. } => {
        self.model = None;
        self.status = PreviewStatus::Failed(error);
      }
      PreviewResult { model, .. } => {
        self.model = model;
        self.status = PreviewStatus::Ready;
      }
    }
    true
  }
}

// ----- a preview that is only an overlay -----

/// The backend of a form whose preview is what the tool draws itself (a sketch pattern): every rebuild is finished at
/// once and has no model, so nothing replaces the model in the viewport.
pub struct OverlayOnly;

struct Finished;

impl PreviewJob for Finished {
  fn poll(&mut self) -> Option<PreviewResult> {
    Some(PreviewResult {
      model: None,
      error: None,
    })
  }

  fn cancel(&mut self) {}
}

impl PreviewBackend for OverlayOnly {
  fn start(&self, _: Arc<Document>, _: StepId) -> Box<dyn PreviewJob> {
    Box::new(Finished)
  }
}

// ----- the real backend: an engine of its own -----

/// Previews on an engine of their own (so the committed model's cache and the history are never touched). Its cache
/// serves the next preview: only the steps from the edited one on are rebuilt.
pub struct EnginePreview {
  engine: Engine,
}

impl EnginePreview {
  pub fn new(engine: Engine) -> Self {
    Self { engine }
  }
}

struct EngineJob {
  handle: Option<RebuildHandle>,
  step: StepId,
}

/// Why the previewed step has no good result, in words.
pub fn step_problem(model: &Model, step: StepId) -> Option<String> {
  if let Some(failure) = model.failure() {
    return Some(failure.to_string());
  }
  match model.report(step).map(|report| &report.status) {
    Some(StepStatus::Built) => None,
    Some(StepStatus::Failed(message)) => Some(message.clone()),
    Some(StepStatus::Stale) => Some(earlier_error(model)),
    Some(StepStatus::Suppressed | StepStatus::RolledBack) | None => {
      Some("The step is suppressed or rolled back, so there is nothing to preview.".to_string())
    }
  }
}

fn earlier_error(model: &Model) -> String {
  let failed = model.reports().iter().find_map(|report| match &report.status {
    StepStatus::Failed(message) => Some((report.id, message.clone())),
    _ => None,
  });
  match failed {
    Some((id, message)) => {
      let name = model
        .document()
        .step(id)
        .map_or_else(String::new, |step| step.name.clone());
      format!("An earlier step fails: '{name}': {message}")
    }
    None => "An earlier step fails.".to_string(),
  }
}

impl PreviewJob for EngineJob {
  fn poll(&mut self) -> Option<PreviewResult> {
    if !self.handle.as_ref()?.is_finished() {
      return None;
    }
    let model = self.handle.take()?.join();
    let error = step_problem(&model, self.step);
    Some(PreviewResult {
      model: error.is_none().then_some(model),
      error,
    })
  }

  fn cancel(&mut self) {
    if let Some(handle) = self.handle.take() {
      // The thread runs on until its current step ends; shutdown waits for it.
      crate::workers::retire(handle);
    }
  }
}

impl Drop for EngineJob {
  fn drop(&mut self) {
    self.cancel();
  }
}

impl PreviewBackend for EnginePreview {
  fn start(&self, document: Arc<Document>, step: StepId) -> Box<dyn PreviewJob> {
    Box::new(EngineJob {
      handle: Some(self.engine.rebuild(document)),
      step,
    })
  }
}
