//! The rebuild engine: walks the timeline, runs each step against the kernel, caches the results and publishes a
//! snapshot.

use std::any::Any;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

use daidalos_kernel::{Axis, Kernel, Plane};

use super::assets::AssetSource;
use super::cache::{Cache, CacheEntry, Outcome, is_suppressed};
use super::context::{Exec, ExecInputs};
use super::error::{StepError, StepResult};
use super::imports;
use super::meshes::{self, MeshSeed, MeshSet};
use super::model::{BodySet, Datum, Model, RebuildStats, SketchOutput, StepOutput, StepReport, StepStatus};
use super::params::Evaluator;
use crate::document::{BodyId, BodyKind, Document, MAX_ERROR_MESSAGE_CHARS, Step, StepId};

/// The stack of the rebuild thread: OpenCascade recurses deeply on complex shapes.
const WORKER_STACK_BYTES: usize = 64 * 1024 * 1024;

/// Which step the rebuild is at: "step `current` of `total`".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
  /// The number of the step that starts now, counting from 1.
  pub current: usize,
  /// The number of steps the rebuild walks (up to the rollback marker).
  pub total: usize,
  /// The step.
  pub step: StepId,
}

struct Inner {
  cache: Mutex<Cache>,
  assets: Option<Arc<dyn AssetSource>>,
}

/// Rebuilds documents. It remembers the result of every step, so the next rebuild starts where something changed.
/// Cloning gives another handle to the same engine; rebuilds of one engine run one after the other.
#[derive(Clone)]
pub struct Engine {
  inner: Arc<Inner>,
}

impl Default for Engine {
  fn default() -> Self {
    Self::new()
  }
}

impl Engine {
  /// An engine without embedded files (imported steps fail).
  pub fn new() -> Self {
    Self::build(None)
  }

  /// An engine that reads the files of imported steps from `assets`.
  pub fn with_assets(assets: Arc<dyn AssetSource>) -> Self {
    Self::build(Some(assets))
  }

  fn build(assets: Option<Arc<dyn AssetSource>>) -> Self {
    Self {
      inner: Arc::new(Inner {
        cache: Mutex::new(Cache::default()),
        assets,
      }),
    }
  }

  /// An engine of its own that starts with this engine's cache (the entries are shared, not copied): the first rebuild
  /// of a scratch document (a preview) runs only the steps from the one that differs. It never changes this engine.
  /// When a rebuild holds the cache right now the fork starts empty instead of making the caller wait.
  pub fn fork(&self) -> Self {
    let cache = match self.inner.cache.try_lock() {
      Ok(cache) => cache.clone(),
      Err(_) => Cache::default(),
    };
    Self {
      inner: Arc::new(Inner {
        cache: Mutex::new(cache),
        assets: self.inner.assets.clone(),
      }),
    }
  }

  /// Forgets the cache: the next rebuild builds every step. Needed when something the steps read changed that the
  /// document does not show (the embedded files).
  pub fn invalidate(&self) {
    self.lock_cache().clear();
  }

  fn lock_cache(&self) -> MutexGuard<'_, Cache> {
    self.inner.cache.lock().unwrap_or_else(|poisoned| {
      let mut cache = poisoned.into_inner();
      cache.clear();
      cache
    })
  }

  /// Rebuilds on a worker thread. A rebuild started while another one of the same engine is running waits behind it
  /// (they share the cache); cancel the old one first for a quick start. Progress arrives on [`RebuildHandle::progress`]; [`RebuildHandle::join`] gives the
  /// snapshot.
  pub fn rebuild(&self, document: Arc<Document>) -> RebuildHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = channel();
    let engine = self.clone();
    let (flag, copy) = (Arc::clone(&cancel), Arc::clone(&document));
    let spawned = Builder::new()
      .name("daidalos-rebuild".into())
      .stack_size(WORKER_STACK_BYTES)
      .spawn(move || engine.run_guarded(copy, &flag, &sender));
    let worker = match spawned {
      Ok(thread) => Worker::Running(thread),
      Err(error) => Worker::Failed(Arc::new(Model::failed(
        Arc::clone(&document),
        format!("cannot start the rebuild thread: {error}"),
      ))),
    };
    RebuildHandle {
      cancel,
      progress: receiver,
      document,
      worker: Some(worker),
    }
  }

  fn run_guarded(&self, document: Arc<Document>, cancel: &AtomicBool, sender: &Sender<Progress>) -> Arc<Model> {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
      self.rebuild_blocking(Arc::clone(&document), cancel, &mut |progress| {
        // The receiver may be gone (the caller lost interest); the rebuild goes on.
        let _ = sender.send(progress);
      })
    }));
    outcome.unwrap_or_else(|panic| Arc::new(Model::failed(document, panic_message(panic.as_ref()))))
  }

  /// Rebuilds on the calling thread. `progress` is called before each step, never while the kernel lock is held, but
  /// while the engine's cache lock is held: do not call this engine from it. Do not call this while holding a
  /// `Kernel` guard (the steps take the lock themselves and it is not reentrant).
  pub fn rebuild_blocking(
    &self,
    document: Arc<Document>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
  ) -> Arc<Model> {
    let mut cache = self.lock_cache();
    let run = Run::new(&document, self.inner.assets.as_deref(), cancel);
    Arc::new(run.walk(&mut cache, progress, Arc::clone(&document)))
  }
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
  let text = panic
    .downcast_ref::<&str>()
    .map(|text| (*text).to_string())
    .or_else(|| panic.downcast_ref::<String>().cloned())
    .unwrap_or_else(|| "unknown".to_string());
  format!("internal error in the rebuild: {text}")
}

enum Worker {
  Running(JoinHandle<Arc<Model>>),
  Failed(Arc<Model>),
}

/// A rebuild on its worker thread. Dropping the handle without joining cancels the rebuild (the thread ends by itself).
pub struct RebuildHandle {
  cancel: Arc<AtomicBool>,
  progress: Receiver<Progress>,
  document: Arc<Document>,
  worker: Option<Worker>,
}

impl Drop for RebuildHandle {
  fn drop(&mut self) {
    self.cancel.store(true, Ordering::Relaxed);
  }
}

impl RebuildHandle {
  /// Progress reports; the channel closes when the rebuild is over.
  pub fn progress(&self) -> &Receiver<Progress> {
    &self.progress
  }

  /// Asks the rebuild to stop; it does so between steps and between the repeated parts of a step (holes, copies).
  pub fn cancel(&self) {
    self.cancel.store(true, Ordering::Relaxed);
  }

  /// Whether the worker has finished.
  pub fn is_finished(&self) -> bool {
    match &self.worker {
      Some(Worker::Running(thread)) => thread.is_finished(),
      _ => true,
    }
  }

  /// Waits for the snapshot. A cancelled rebuild gives the steps built so far ([`Model::is_cancelled`]).
  pub fn join(mut self) -> Arc<Model> {
    match self.worker.take() {
      Some(Worker::Running(thread)) => thread.join().unwrap_or_else(|_| {
        Arc::new(Model::failed(
          Arc::clone(&self.document),
          "the rebuild thread stopped unexpectedly".into(),
        ))
      }),
      Some(Worker::Failed(model)) => model,
      None => Arc::new(Model::failed(Arc::clone(&self.document), "already joined".into())),
    }
  }
}

/// The cache entry and output of a step that was built; `None` when the rebuild was cancelled meanwhile.
type StepRun = Option<(CacheEntry, StepOutput)>;

/// One walk over the timeline.
struct Run<'a> {
  document: &'a Document,
  assets: Option<&'a dyn AssetSource>,
  cancel: &'a AtomicBool,
  eval: Evaluator,
  index_of: HashMap<StepId, usize>,
  produced: HashMap<StepId, Vec<BodyId>>,
  end: usize,
  /// Time the STEP worker has run in this rebuild (see `imports::WORKER_TIME_BUDGET`).
  worker_time: Cell<Duration>,
}

fn produced_by(document: &Document) -> HashMap<StepId, Vec<BodyId>> {
  let mut produced: HashMap<StepId, Vec<BodyId>> = HashMap::new();
  for body in document.bodies() {
    if let BodyKind::Solid { created_by } = &body.kind {
      produced.entry(*created_by).or_default().push(body.id);
    }
  }
  produced
}

fn shorten(message: String) -> String {
  if message.chars().count() > MAX_ERROR_MESSAGE_CHARS {
    message.chars().take(MAX_ERROR_MESSAGE_CHARS).collect()
  } else {
    message
  }
}

impl<'a> Run<'a> {
  fn new(document: &'a Document, assets: Option<&'a dyn AssetSource>, cancel: &'a AtomicBool) -> Self {
    let end = document
      .rollback()
      .and_then(|marker| document.step_index(marker))
      .map_or(document.timeline().len(), |index| index + 1);
    Self {
      document,
      assets,
      cancel,
      eval: Evaluator::new(document.parameters()),
      index_of: document
        .timeline()
        .iter()
        .enumerate()
        .map(|(index, step)| (step.id, index))
        .collect(),
      produced: produced_by(document),
      end,
      worker_time: Cell::new(Duration::ZERO),
    }
  }

  fn walk(&self, cache: &mut Cache, progress: &mut dyn FnMut(Progress), document: Arc<Document>) -> Model {
    self.prepare_meshes(cache);
    let mut stats = RebuildStats::default();
    let mut walked = 0;
    let mut cancelled = false;
    for (index, step) in self.document.timeline().iter().enumerate().take(self.end) {
      progress(Progress {
        current: index + 1,
        total: self.end,
        step: step.id,
      });
      if self.cancel.load(Ordering::Relaxed) {
        cancelled = true;
        break;
      }
      match self.visit(cache, index, step, &mut stats) {
        Some(failed) => {
          walked = index + 1;
          if failed {
            break;
          }
        }
        None => {
          cancelled = true;
          break;
        }
      }
    }
    if cancelled {
      // Entries after the step that was not built have not been checked against the changes.
      cache.truncate(walked);
    }
    self.snapshot(cache, document, walked, stats, cancelled)
  }

  /// Loads the mesh bodies when the records changed since the cache was made; the cache is dropped then, because
  /// every step passes the meshes on.
  fn prepare_meshes(&self, cache: &mut Cache) {
    let key = meshes::key_of(self.document);
    // A seed with problems is not kept: a transient read error is retried on the next rebuild.
    if cache
      .seed
      .as_ref()
      .is_some_and(|(old, seed)| *old == key && seed.problems.is_empty())
    {
      return;
    }
    cache.clear();
    let seed = meshes::load(&key, self.assets);
    cache.seed = Some((key, Arc::new(seed)));
  }

  fn seed(cache: &Cache) -> Arc<MeshSeed> {
    cache
      .seed
      .as_ref()
      .map(|(_, seed)| Arc::clone(seed))
      .unwrap_or_default()
  }

  /// Takes the step from the cache or builds it. `Some(true)` when it failed, `None` when cancelled.
  fn visit(&self, cache: &mut Cache, index: usize, step: &Arc<Step>, stats: &mut RebuildStats) -> Option<bool> {
    let produced = self.produced.get(&step.id).map_or(&[][..], Vec::as_slice);
    let valid = cache
      .entries
      .get(index)
      .is_some_and(|entry| entry.is_valid(step, produced, &self.eval));
    if valid {
      stats.reused += 1;
    } else {
      cache.truncate(index);
      let (entry, output) = self.build(cache, index, step, produced)?;
      stats.executed.push(step.id);
      cache.push(entry, output);
    }
    Some(matches!(cache.entries[index].outcome, Outcome::Failed(_)))
  }

  fn build(&self, cache: &Cache, index: usize, step: &Arc<Step>, produced: &[BodyId]) -> StepRun {
    let before: BodySet = index
      .checked_sub(1)
      .map(|previous| cache.outputs[previous].bodies.clone())
      .unwrap_or_default();
    let meshes = index.checked_sub(1).map_or_else(
      || Self::seed(cache).meshes.clone(),
      |previous| cache.outputs[previous].meshes.clone(),
    );
    self.eval.take_used();
    let result = if is_suppressed(step) {
      Ok(StepOutput {
        bodies: before,
        meshes,
        ..StepOutput::default()
      })
    } else {
      self.execute(cache, index, step, produced, (before, meshes))
    };
    let entry = |outcome| CacheEntry {
      step: Arc::clone(step),
      produced: produced.to_vec(),
      used: self.eval.take_used(),
      outcome,
    };
    match result {
      Ok(output) => Some((entry(Outcome::Built), output)),
      Err(StepError::Failed(message)) => Some((entry(Outcome::Failed(shorten(message))), StepOutput::default())),
      Err(StepError::Cancelled) => None,
    }
  }

  /// Runs one step with the kernel lock held for exactly this long.
  fn execute(
    &self,
    cache: &Cache,
    index: usize,
    step: &Step,
    produced: &[BodyId],
    before: (BodySet, MeshSet),
  ) -> StepResult<StepOutput> {
    // An imported STEP file is read in the worker process before the lock is taken: other work (tessellation for the
    // viewport) is not blocked while the worker runs, and a cancel kills it.
    let prefetched = imports::prefetch(step, self.assets, self.cancel, &self.worker_time);
    if matches!(prefetched, Some(Err(StepError::Cancelled))) {
      return Err(StepError::Cancelled);
    }
    let seed = Self::seed(cache);
    let kernel = Kernel::lock();
    let inputs = ExecInputs {
      mesh_problems: &seed.problems,
      kernel: &kernel,
      document: self.document,
      eval: &self.eval,
      assets: self.assets,
      cancel: self.cancel,
      earlier: &cache.outputs[..index],
      index_of: &self.index_of,
      produced,
      prefetched,
    };
    let mut cx = Exec::new(inputs, before.0, before.1);
    step.kind.accept(&mut cx)?;
    Ok(cx.into_output())
  }

  fn snapshot(
    &self,
    cache: &Cache,
    document: Arc<Document>,
    walked: usize,
    stats: RebuildStats,
    cancelled: bool,
  ) -> Model {
    let reports = self
      .document
      .timeline()
      .iter()
      .enumerate()
      .map(|(index, step)| StepReport {
        id: step.id,
        status: self.status(cache, index, step, walked),
        warnings: cache
          .outputs
          .get(index)
          .filter(|_| index < walked)
          .map_or_else(Vec::new, |o| o.warnings.clone()),
      })
      .collect();
    let (bodies, meshes) = last_built(cache, walked);
    let (sketches, planes, axes) = datums(cache, walked);
    Model {
      document,
      reports,
      bodies,
      meshes,
      sketches,
      planes,
      axes,
      mesh_problems: Self::seed(cache).problems.clone(),
      stats,
      cancelled,
      failure: None,
    }
  }

  fn status(&self, cache: &Cache, index: usize, step: &Step, walked: usize) -> StepStatus {
    if index >= self.end {
      return StepStatus::RolledBack;
    }
    match cache.entries.get(index).filter(|_| index < walked) {
      None => StepStatus::Stale,
      Some(CacheEntry {
        outcome: Outcome::Failed(message),
        ..
      }) => StepStatus::Failed(message.clone()),
      Some(_) if is_suppressed(step) => StepStatus::Suppressed,
      Some(_) => StepStatus::Built,
    }
  }
}

/// What the steps that were built left behind: sketches, construction planes and construction axes.
type Datums = (
  BTreeMap<StepId, Arc<SketchOutput>>,
  BTreeMap<StepId, Plane>,
  BTreeMap<StepId, Axis>,
);

fn datums(cache: &Cache, walked: usize) -> Datums {
  let (mut sketches, mut planes, mut axes) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
  for index in 0..walked.min(cache.entries.len()) {
    let entry = &cache.entries[index];
    if entry.outcome != Outcome::Built || is_suppressed(&entry.step) {
      continue;
    }
    match &cache.outputs[index].datum {
      Datum::Sketch(output) => {
        sketches.insert(entry.step.id, Arc::clone(output));
      }
      Datum::Plane(plane) => {
        planes.insert(entry.step.id, *plane);
      }
      Datum::Axis(axis) => {
        axes.insert(entry.step.id, *axis);
      }
      _ => {}
    }
  }
  (sketches, planes, axes)
}

/// The bodies and mesh bodies after the last step that was built (the loaded meshes when none was).
fn last_built(cache: &Cache, walked: usize) -> (BodySet, MeshSet) {
  (0..walked)
    .rev()
    .find(|&index| cache.entries[index].outcome == Outcome::Built)
    .map(|index| (cache.outputs[index].bodies.clone(), cache.outputs[index].meshes.clone()))
    .unwrap_or_else(|| (BodySet::new(), Run::seed(cache).meshes.clone()))
}

impl Model {
  /// A snapshot for a rebuild that broke as a whole.
  pub(super) fn failed(document: Arc<Document>, message: String) -> Self {
    let reports = document
      .timeline()
      .iter()
      .map(|step| StepReport {
        id: step.id,
        status: StepStatus::Stale,
        warnings: Vec::new(),
      })
      .collect();
    Self {
      document,
      reports,
      bodies: BodySet::new(),
      meshes: MeshSet::new(),
      sketches: BTreeMap::new(),
      planes: BTreeMap::new(),
      axes: BTreeMap::new(),
      mesh_problems: Vec::new(),
      stats: RebuildStats::default(),
      cancelled: false,
      failure: Some(message),
    }
  }
}
