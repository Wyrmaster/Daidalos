//! The session: the document being edited and everything that hangs on it. It owns the `History` (every edit goes
//! through it, so undo and redo work), the rebuild `Engine`, the asset store and the newest `Model`, rebuilds after
//! every change on the engine's worker thread, stores the step states of a finished rebuild in the document, and tells
//! observers (browser, properties panel, viewport, tools) what changed.
//!
//! The session itself needs no GTK: a rebuild is polled with `poll` (the GTK side, `drive.rs`, calls it from a timer;
//! the tests call `wait_idle`). All methods take `&self` and no observer runs while the session is borrowed, so an
//! observer may read the session and make further edits.

pub mod drive;
pub mod edit;
pub mod groups;
mod steps;
pub mod view;

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use daidalos_io::import::AssetStore;
use daidalos_model::document::{BodyId, Document, StepId, StepState};
use daidalos_model::history::History;
use daidalos_model::rebuild::{Engine, Model, Progress, RebuildHandle};

pub use edit::{DeletePlan, EditError, EditResult};
pub use view::{Group, RowKey, ViewState};

/// What changed in a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
  /// The document was replaced by an edit, an undo, a redo or loading.
  Document,
  /// A finished rebuild stored new step states in the document.
  States,
  /// A new model is available (a finished rebuild, or a loaded one).
  Model,
  /// Visibility or the focused row changed.
  View,
  /// A rebuild started, advanced or ended.
  Rebuild,
  /// The document was saved (it is not dirty any more).
  Saved,
}

/// Handle of an observer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObserverId(u64);

type Observer = Rc<dyn Fn(&Session, Change)>;

/// A running rebuild and the edit it started from.
struct Active {
  handle: RebuildHandle,
  serial: u64,
}

struct Inner {
  history: History,
  engine: Engine,
  assets: AssetStore,
  model: Option<Arc<Model>>,
  view: ViewState,
  rebuild: Option<Active>,
  /// Counts edits, undos, redos and loads (not state amendments): a model made for an older number is stale.
  serial: u64,
  /// A rebuild is wanted and has not started yet.
  wanted: bool,
  /// The user cancelled: the wanted rebuild waits for `retry` or the next edit.
  paused: bool,
  progress: Option<Progress>,
  /// Rebuilds that were cancelled because the document was replaced; their threads may still run (`stop_workers`).
  retired: Vec<RebuildHandle>,
  /// Counts the edits that need no rebuild (visibility); they must not make a running rebuild stale, so they have a
  /// counter of their own (`Session::serial` adds both).
  quiet_edits: u64,
  /// A document was just loaded (opened, new, a demo) and no model of it has been announced yet (FR-19).
  just_loaded: bool,
  /// The body ids from before the edits that the next current model has not seen yet (T-109): new bodies join the group
  /// of the body they came from. Never set by undo, redo or load, so bodies that come back are not "new".
  known_bodies: Option<BTreeSet<BodyId>>,
}

/// A copy of what the panels draw from.
#[derive(Clone)]
pub struct Snapshot {
  pub document: Arc<Document>,
  pub model: Option<Arc<Model>>,
  pub view: ViewState,
}

impl Snapshot {
  /// Whether the item is shown: a body by the document's flag, a sketch or construction step by the view state.
  pub fn is_visible(&self, key: &RowKey) -> bool {
    match key {
      RowKey::Body(id) => self.document.body(*id).is_none_or(|body| body.visible),
      RowKey::UserGroup(id) => self.group_visible(*id),
      _ => self.view.is_visible(key),
    }
  }

  /// A group shows when anything inside it shows (an empty group shows).
  fn group_visible(&self, id: daidalos_model::document::GroupId) -> bool {
    let items = self.document.group_items(id).unwrap_or_default();
    items.is_empty() || items.iter().any(|item| self.is_item_visible(*item))
  }

  fn is_item_visible(&self, item: daidalos_model::document::GroupItem) -> bool {
    use daidalos_model::document::GroupItem;
    match item {
      GroupItem::Body(id) => self.is_visible(&RowKey::Body(id)),
      GroupItem::Sketch(id) => self.view.is_visible(&RowKey::Step(id)),
    }
  }
}

pub struct Session {
  inner: RefCell<Inner>,
  observers: RefCell<Vec<(ObserverId, Observer)>>,
  next_observer: Cell<u64>,
}

/// The sketches and construction steps (the steps that have an eye).
fn hideable_steps(document: &Document) -> Vec<RowKey> {
  document
    .timeline()
    .iter()
    .filter(|step| edit::is_sketch(&step.kind) || edit::is_construction(&step.kind))
    .map(|step| RowKey::Step(step.id))
    .collect()
}

impl Session {
  /// An empty session with an empty document.
  pub fn new() -> Rc<Self> {
    let assets = AssetStore::new();
    let session = Rc::new(Self {
      inner: RefCell::new(Inner {
        history: History::new(Document::new()),
        engine: Engine::with_assets(Arc::new(assets.clone())),
        assets,
        model: None,
        view: ViewState::default(),
        rebuild: None,
        serial: 0,
        wanted: false,
        paused: false,
        progress: None,
        retired: Vec::new(),
        quiet_edits: 0,
        just_loaded: false,
        known_bodies: None,
      }),
      observers: RefCell::default(),
      next_observer: Cell::new(0),
    });
    crate::workers::register(&session);
    session
  }

  /// Cancels the rebuild and waits until its thread (and those of rebuilds that were replaced) has ended, so nothing
  /// runs inside the kernel when the process exits (T-52). Returns how many threads it waited for. The model stays
  /// out of date; call it only when the session is going away.
  pub fn stop_workers(&self) -> usize {
    let handles: Vec<RebuildHandle> = {
      let mut inner = self.inner.borrow_mut();
      let active = inner.rebuild.take().map(|active| active.handle);
      inner.wanted = false;
      inner.retired.drain(..).chain(active).collect()
    };
    let count = handles.len();
    for handle in handles {
      handle.cancel();
      handle.join();
    }
    count
  }

  /// True once after a document was loaded (opened, new, a demo): the model that is announced next belongs to it. The
  /// viewport fits that one model whatever the setting "Auto-fit view" says (FR-19).
  pub fn take_just_loaded(&self) -> bool {
    std::mem::take(&mut self.inner.borrow_mut().just_loaded)
  }

  /// Counts edits, undos, redos and loads (not the states a rebuild stores): a result computed from the document at
  /// one number is out of date at another.
  pub fn serial(&self) -> u64 {
    let inner = self.inner.borrow();
    inner.serial + inner.quiet_edits
  }

  // ----- observers -----

  /// Calls `observer` after every change from now on.
  pub fn connect(&self, observer: impl Fn(&Session, Change) + 'static) -> ObserverId {
    let id = ObserverId(self.next_observer.get());
    self.next_observer.set(id.0 + 1);
    self.observers.borrow_mut().push((id, Rc::new(observer)));
    id
  }

  fn notify(&self, change: Change) {
    let observers: Vec<Observer> = self.observers.borrow().iter().map(|(_, o)| Rc::clone(o)).collect();
    for observer in observers {
      observer(self, change);
    }
  }

  // ----- reading -----

  pub fn document(&self) -> Arc<Document> {
    Arc::clone(self.inner.borrow().history.document())
  }

  /// The newest model (made from a document that may differ in names and states from the current one).
  pub fn model(&self) -> Option<Arc<Model>> {
    self.inner.borrow().model.clone()
  }

  pub fn view(&self) -> ViewState {
    self.inner.borrow().view.clone()
  }

  /// The bodies the document hides (the viewport leaves them out).
  pub fn hidden_bodies(&self) -> Vec<daidalos_model::document::BodyId> {
    self
      .document()
      .bodies()
      .iter()
      .filter(|body| !body.visible)
      .map(|body| body.id)
      .collect()
  }

  /// Whether the item is shown (see `Snapshot::is_visible`).
  pub fn is_visible(&self, key: &RowKey) -> bool {
    self.snapshot().is_visible(key)
  }

  pub fn snapshot(&self) -> Snapshot {
    let inner = self.inner.borrow();
    Snapshot {
      document: Arc::clone(inner.history.document()),
      model: inner.model.clone(),
      view: inner.view.clone(),
    }
  }

  /// An engine for scratch rebuilds (previews): it starts with this engine's cache entries (shared, not copied), so
  /// a preview runs only the steps from the edited one on. It never changes this engine.
  pub fn fork_engine(&self) -> Engine {
    self.inner.borrow().engine.fork()
  }

  pub fn assets(&self) -> AssetStore {
    self.inner.borrow().assets.clone()
  }

  pub fn can_undo(&self) -> bool {
    self.inner.borrow().history.can_undo()
  }

  pub fn can_redo(&self) -> bool {
    self.inner.borrow().history.can_redo()
  }

  pub fn undo_label(&self) -> Option<String> {
    self.inner.borrow().history.undo_label().map(str::to_string)
  }

  pub fn is_dirty(&self) -> bool {
    self.inner.borrow().history.is_dirty()
  }

  /// Whether a rebuild runs or waits to start (a cancelled one waits for `retry`, it is not rebuilding).
  pub fn is_rebuilding(&self) -> bool {
    let inner = self.inner.borrow();
    inner.rebuild.is_some() || (inner.wanted && !inner.paused)
  }

  /// Whether the user cancelled the rebuild and the model is out of date (until `retry` or the next edit).
  pub fn is_cancelled(&self) -> bool {
    let inner = self.inner.borrow();
    inner.paused && inner.wanted && inner.rebuild.is_none()
  }

  /// The step the running rebuild is at.
  pub fn progress(&self) -> Option<Progress> {
    self.inner.borrow().progress
  }

  // ----- loading -----

  /// Replaces the document by `document` with an empty asset store (no undo history, view state reset, counts as
  /// saved) and starts a rebuild: the New action.
  pub fn load_document(&self, document: Document) {
    self.load_project(document, AssetStore::new(), false);
  }

  /// Replaces the document and the files it embeds (no undo history, view state reset) and starts a rebuild with a new
  /// engine, so nothing of the old document stays cached. `dirty` marks it as not saved (a recovered copy); opening a
  /// project passes false.
  pub fn load_project(&self, document: Document, assets: AssetStore, dirty: bool) {
    {
      let mut inner = self.inner.borrow_mut();
      Self::reset(&mut inner, document);
      if dirty {
        inner.history.mark_unsaved();
      }
      inner.engine = Engine::with_assets(Arc::new(assets.clone()));
      inner.assets = assets;
      inner.model = None;
      inner.wanted = true;
    }
    self.notify(Change::Document);
    self.notify(Change::Model);
    self.kick();
  }

  /// Remembers the current document as the saved one (the title stops showing unsaved changes).
  pub fn mark_saved(&self) {
    self.inner.borrow_mut().history.mark_saved();
    self.notify(Change::Saved);
  }

  /// The model for the STEP part of a project file: the newest one when it belongs to the current document (no
  /// rebuild running, waiting or cancelled).
  pub fn current_model(&self) -> Option<Arc<Model>> {
    let inner = self.inner.borrow();
    let busy = inner.rebuild.is_some() || inner.wanted;
    inner.model.clone().filter(|_| !busy)
  }

  /// Replaces the document by one that is already built (a demo): its engine keeps the step cache, so the first
  /// rebuild after an edit starts where something changed.
  pub fn load_built(&self, engine: Engine, model: Arc<Model>) {
    {
      let mut inner = self.inner.borrow_mut();
      Self::reset(&mut inner, Document::clone(model.document()));
      inner.engine = engine;
      // A demo has no files of its own; the store of the previous project must not leak into it.
      inner.assets = AssetStore::new();
    }
    self.notify(Change::Document);
    self.adopt(model);
  }

  fn reset(inner: &mut Inner, document: Document) {
    if let Some(active) = inner.rebuild.take() {
      active.handle.cancel();
      inner.retired.retain(|old| !old.is_finished());
      inner.retired.push(active.handle);
    }
    inner.view = ViewState::default();
    inner.history = History::new(document);
    inner.serial += 1;
    inner.wanted = false;
    inner.paused = false;
    inner.progress = None;
    inner.just_loaded = true;
    inner.known_bodies = None;
  }

  // ----- the rebuild -----

  /// Starts the wanted rebuild unless one is running (a running one is cancelled and the next one starts when it ends).
  fn kick(&self) {
    let started = {
      let mut inner = self.inner.borrow_mut();
      if !inner.wanted || inner.paused {
        false
      } else if let Some(active) = &inner.rebuild {
        active.handle.cancel();
        false
      } else {
        inner.wanted = false;
        inner.progress = None;
        let document = Arc::clone(inner.history.document());
        let handle = inner.engine.rebuild(document);
        let serial = inner.serial;
        inner.rebuild = Some(Active { handle, serial });
        true
      }
    };
    if started {
      self.notify(Change::Rebuild);
    }
  }

  /// Takes the result of the rebuild when it is done and drains its progress. Returns whether a rebuild is still
  /// running or waits to start. Call it from a timer (`drive::follow_rebuilds`) or in a loop (`wait_idle`).
  pub fn poll(&self) -> bool {
    let progressed = self.drain_progress();
    let finished = self.take_finished();
    let ended = finished.is_some();
    if let Some((model, serial)) = finished {
      self.finish(&model, serial);
    }
    if progressed && !ended {
      self.notify(Change::Rebuild);
    }
    self.is_rebuilding()
  }

  fn drain_progress(&self) -> bool {
    let mut guard = self.inner.borrow_mut();
    let inner = &mut *guard;
    let Some(active) = &inner.rebuild else {
      return false;
    };
    let mut changed = false;
    while let Ok(progress) = active.handle.progress().try_recv() {
      inner.progress = Some(progress);
      changed = true;
    }
    changed
  }

  fn take_finished(&self) -> Option<(Arc<Model>, u64)> {
    let mut inner = self.inner.borrow_mut();
    if !inner.rebuild.as_ref()?.handle.is_finished() {
      return None;
    }
    let active = inner.rebuild.take()?;
    inner.progress = None;
    Some((active.handle.join(), active.serial))
  }

  fn finish(&self, model: &Arc<Model>, serial: u64) {
    let current = serial == self.inner.borrow().serial && !model.is_cancelled();
    if current {
      self.adopt(Arc::clone(model));
    }
    self.notify(Change::Rebuild);
    self.kick();
  }

  /// Makes `model` the newest one and stores its step states in the document.
  fn adopt(&self, model: Arc<Model>) {
    let states = self.store_states(&model);
    let groups = self.store_groups(&model);
    let amended = states || groups;
    self.inner.borrow_mut().model = Some(model);
    if amended {
      self.notify(Change::States);
    }
    self.notify(Change::Model);
  }

  /// Puts the states of the rebuild into the document without an undo entry; false when they are the ones it holds.
  fn store_states(&self, model: &Model) -> bool {
    let mut inner = self.inner.borrow_mut();
    let known: Vec<(StepId, StepState)> = inner
      .history
      .document()
      .timeline()
      .iter()
      .map(|step| (step.id, step.state.clone()))
      .collect();
    let differs = model
      .document_states()
      .iter()
      .any(|state| known.iter().any(|known| known.0 == state.0 && known.1 != state.1));
    differs && Self::amend_states(&mut inner, model)
  }

  fn amend_states(inner: &mut Inner, model: &Model) -> bool {
    match inner.history.amend(|document| document.apply_model(model)) {
      Ok(stored) => stored,
      Err(error) => {
        eprintln!("daidalos: the step states of the rebuild could not be stored: {error}");
        debug_assert!(false, "{error}");
        false
      }
    }
  }

  /// Cancels the running (or waiting) rebuild. The model stays out of date: the rebuild is still wanted but waits until
  /// `retry` or the next edit.
  pub fn cancel_rebuild(&self) {
    {
      let mut inner = self.inner.borrow_mut();
      if inner.rebuild.is_none() && !inner.wanted {
        return;
      }
      inner.wanted = true;
      inner.paused = true;
      if let Some(active) = &inner.rebuild {
        active.handle.cancel();
      }
    }
    self.notify(Change::Rebuild);
  }

  /// Starts the cancelled rebuild again.
  pub fn retry(&self) {
    self.inner.borrow_mut().paused = false;
    self.kick();
    self.notify(Change::Rebuild);
  }

  // ----- edits (all through the history) -----

  /// Runs an edit of the document as one undo entry. The document is unchanged when it fails. After it a rebuild runs.
  /// An edit also ends the "just loaded" state: the model that follows is the owner's change, not the opened file.
  pub fn edit<R>(
    &self,
    label: impl Into<String>,
    change: impl FnOnce(&mut Document) -> EditResult<R>,
  ) -> EditResult<R> {
    let result = {
      let mut inner = self.inner.borrow_mut();
      let bodies: BTreeSet<_> = inner.history.document().bodies().iter().map(|body| body.id).collect();
      let result = inner.history.edit(label, change)?;
      inner.just_loaded = false;
      inner.known_bodies.get_or_insert(bodies);
      Self::after_edit(&mut inner);
      result
    };
    self.notify(Change::Document);
    self.kick();
    Ok(result)
  }

  /// An edit that changes nothing the rebuild reads (the visibility of a body): an undo entry, no rebuild, and the
  /// model in use stays valid.
  pub fn edit_no_rebuild<R>(
    &self,
    label: impl Into<String>,
    change: impl FnOnce(&mut Document) -> EditResult<R>,
  ) -> EditResult<R> {
    let result = {
      let mut inner = self.inner.borrow_mut();
      let result = inner.history.edit(label, change)?;
      inner.quiet_edits += 1;
      result
    };
    self.notify(Change::Document);
    Ok(result)
  }

  fn after_edit(inner: &mut Inner) {
    inner.serial += 1;
    inner.wanted = true;
    inner.paused = false;
  }

  /// Whether `name` is acceptable for `key`; the message is what the rename field shows. Nothing changes.
  pub fn check_rename(&self, key: &RowKey, name: &str) -> Result<(), String> {
    let mut copy = Document::clone(&self.document());
    edit::rename(&mut copy, key, name).map_err(|error| error.0)
  }

  /// Renames a body, step or parameter. Renaming to the name it has is not an edit.
  pub fn rename(&self, key: &RowKey, name: &str) -> EditResult<()> {
    self.check_rename(key, name).map_err(EditError)?;
    if self.name_of(key).as_deref() == Some(name) {
      return Ok(());
    }
    let label = format!("Rename to '{name}'");
    if matches!(key, RowKey::UserGroup(_)) {
      return self.edit_no_rebuild(label, |document| edit::rename(document, key, name));
    }
    self.edit(label, |document| edit::rename(document, key, name))
  }

  /// The name of what `key` stands for.
  pub fn name_of(&self, key: &RowKey) -> Option<String> {
    let inner = self.inner.borrow();
    let document = inner.history.document();
    match key {
      RowKey::Group(group) => Some(group.title().to_string()),
      RowKey::UserGroup(id) => document.group(*id).map(|group| group.name.clone()),
      RowKey::Body(id) => document.body(*id).map(|body| body.name.clone()),
      RowKey::Step(id) => document.step(*id).map(|step| step.name.clone()),
      RowKey::Parameter(name) => Some(name.clone()),
    }
  }

  /// The step that suppressing `key` would act on: the step itself, or the step that made a body.
  pub fn suppress_target(&self, key: &RowKey) -> Option<StepId> {
    edit::creator_of(&self.document(), key)
  }

  /// Whether the step behind `key` is suppressed.
  pub fn is_suppressed(&self, key: &RowKey) -> bool {
    let document = self.document();
    edit::creator_of(&document, key)
      .and_then(|id| document.step(id))
      .is_some_and(|step| step.state == StepState::Suppressed)
  }

  /// Suppresses or restores the step behind `key`.
  pub fn set_suppressed(&self, key: &RowKey, suppressed: bool) -> EditResult<()> {
    let id = self
      .suppress_target(key)
      .ok_or_else(|| EditError("This item has no step to suppress.".into()))?;
    let name = self.name_of(&RowKey::Step(id)).unwrap_or_default();
    let verb = if suppressed { "Suppress" } else { "Unsuppress" };
    self.edit(format!("{verb} '{name}'"), |document| {
      document.set_suppressed(id, suppressed).map_err(EditError::from)
    })
  }

  /// What deleting `key` would do.
  pub fn delete_plan(&self, key: &RowKey) -> Option<DeletePlan> {
    edit::delete_plan(&self.document(), key)
  }

  /// Deletes `key`; returns the names of the steps that were flagged because they depended on it.
  pub fn delete(&self, key: &RowKey) -> EditResult<Vec<String>> {
    let what = self.delete_plan(key).map_or_else(String::new, |plan| plan.what);
    let label = format!("Delete {what}");
    if matches!(key, RowKey::UserGroup(_)) {
      return self.edit_no_rebuild(label, |document| edit::delete(document, key));
    }
    self.edit(label, |document| edit::delete(document, key))
  }

  pub fn undo(&self) -> Option<String> {
    self.travel(History::undo)
  }

  pub fn redo(&self) -> Option<String> {
    self.travel(History::redo)
  }

  fn travel(&self, step: impl FnOnce(&mut History) -> Option<String>) -> Option<String> {
    let (label, quiet) = {
      let mut inner = self.inner.borrow_mut();
      let before = Arc::clone(inner.history.document());
      let label = step(&mut inner.history)?;
      // An entry that only changed groups or what is shown needs no rebuild, and the bodies of an edit still waiting
      // for its rebuild stay "known".
      let quiet = edit::same_build_input(&before, inner.history.document());
      if quiet {
        inner.quiet_edits += 1;
      } else {
        inner.known_bodies = None;
        Self::after_edit(&mut inner);
      }
      (label, quiet)
    };
    self.notify(Change::Document);
    if !quiet {
      self.kick();
    }
    Some(label)
  }

  // ----- visibility and focus -----

  /// Shows or hides a body, sketch or construction step. A body's flag is stored in the document, so this is an undo
  /// entry ("Hide 'Block'") without a rebuild; sketches and construction steps are view state of the session.
  pub fn set_visible(&self, key: &RowKey, visible: bool) {
    if self.is_visible(key) == visible {
      return;
    }
    match key {
      RowKey::Body(id) => {
        let name = self.name_of(key).unwrap_or_default();
        let label = format!("{} '{name}'", if visible { "Show" } else { "Hide" });
        let result = self.edit_no_rebuild(label, |document| {
          document.set_body_visible(*id, visible).map_err(EditError::from)
        });
        if let Err(error) = result {
          eprintln!("daidalos: {error}");
        }
      }
      RowKey::UserGroup(id) => self.set_group_visible(*id, visible),
      _ => {
        self.inner.borrow_mut().view.set_visible(key.clone(), visible);
        self.notify(Change::View);
      }
    }
  }

  fn set_bodies_visible(&self, label: &str, visible_of: impl Fn(&RowKey) -> bool) {
    let result = self.edit_no_rebuild(label, |document| {
      let ids: Vec<_> = document.bodies().iter().map(|body| body.id).collect();
      for id in ids {
        document.set_body_visible(id, visible_of(&RowKey::Body(id)))?;
      }
      Ok(())
    });
    if let Err(error) = result {
      eprintln!("daidalos: {error}");
    }
  }

  /// Hides every body and sketch except `key`.
  pub fn show_only(&self, key: &RowKey) {
    let bodies = self.document();
    if bodies
      .bodies()
      .iter()
      .any(|body| body.visible != (RowKey::Body(body.id) == *key))
    {
      self.set_bodies_visible("Show only", |body| body == key);
    }
    let changed = {
      let mut inner = self.inner.borrow_mut();
      let all = hideable_steps(inner.history.document());
      inner.view.show_only(key, all)
    };
    if changed {
      self.notify(Change::View);
    }
  }

  pub fn show_all(&self) {
    if self.document().bodies().iter().any(|body| !body.visible) {
      self.set_bodies_visible("Show all", |_| true);
    }
    if self.inner.borrow_mut().view.show_all() {
      self.notify(Change::View);
    }
  }

  /// The row whose details the properties panel shows when nothing is selected in the viewport.
  pub fn set_focus(&self, focus: Option<RowKey>) {
    let changed = {
      let mut inner = self.inner.borrow_mut();
      let changed = inner.view.focus != focus;
      inner.view.focus = focus;
      changed
    };
    if changed {
      self.notify(Change::View);
    }
  }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_groups;
#[cfg(test)]
mod tests_groups_attack;

impl Drop for Session {
  fn drop(&mut self) {
    self.stop_workers();
  }
}
