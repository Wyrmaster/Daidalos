//! File handling of the window (T-42): New, Open, Save, Save As, recent files, the unsaved-changes question, autosave
//! and the offer to recover after a crash. `project.rs` converts between session and project, `prompts.rs` holds the
//! dialogs.

mod decision;
mod project;
mod prompts;
pub mod thumbnail;

use crate::session::Session;
use crate::toasts;
use crate::workers;
use adw::prelude::*;
use daidalos_io::project::{PROJECT_EXTENSION, Project, read_project};
use daidalos_io::recovery::{self, AutosaveConfig, Autosaver, RecoverableFile, TickOutcome};
use daidalos_model::document::Document;
use decision::{Answer, Reason, RecoveryAnswer, SaveState, proceeds, recent_entries, save_state};
use gtk::{gio, glib};
use project::{SaveSnapshot, display_name, open_project, with_extension};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How often the autosaver is asked whether a recovery copy is due (the copy interval itself is its own setting).
const AUTOSAVE_CHECK: Duration = Duration::from_secs(10);
/// How many files the recent menu lists.
const RECENT_LISTED: usize = 10;

/// What runs once the document may be dropped (nothing unsaved, or the user saved or discarded it).
type Next = Box<dyn FnOnce()>;
/// An action handler of the file actions.
type Run = fn(&Rc<Files>);

/// The state of file handling of one window.
pub struct Files {
  window: glib::WeakRef<adw::ApplicationWindow>,
  session: Rc<Session>,
  toasts: adw::ToastOverlay,
  title: adw::WindowTitle,
  /// The project file being edited; `None` for a document that was never saved.
  path: RefCell<Option<PathBuf>>,
  /// The autosaver; `None` while it is off or while a tick has it on a worker thread.
  autosaver: RefCell<Option<Autosaver>>,
  /// A tick is writing a recovery copy on a worker thread.
  autosave_writing: Cell<bool>,
  /// The name the recovery copies carry (kept here because the autosaver may be away on a worker thread).
  copies_original: RefCell<Option<PathBuf>>,
  /// The recovery copies are to be removed (a clean save or close) as soon as a running tick is done; shared with the
  /// worker, which removes them itself so a window that closes meanwhile does not leave them.
  discard_copies: Arc<AtomicBool>,
  /// The user was told once that automatic copies are off or failed.
  autosave_told: Cell<bool>,
  /// A project is being written in the background: another save waits for it to end.
  saving: Cell<bool>,
  /// Renders the thumbnail of the project file (PNG, at most 256 px); `None` when there is nothing to render.
  thumbnail: Option<Box<dyn Fn() -> Option<Vec<u8>>>>,
  /// Set once the user has answered the unsaved-changes question for the close that is under way.
  closing: Cell<bool>,
  /// The unsaved-changes question is on screen: another request (second close, Ctrl+Q, New) does not stack a dialog.
  asking: Cell<bool>,
  /// A project is being read in the background: another Open waits for it to end.
  opening: Cell<bool>,
  /// The menu of the recent files button.
  recent: gio::Menu,
  /// False in smoke and bench runs: no autosave, no recovery offer, no recent list.
  real_run: bool,
}

impl Files {
  /// Builds the file handling of `window` and installs `win.new`, `win.open`, `win.open-recent`, `win.save` and
  /// `win.save-as`.
  pub fn install(
    window: &adw::ApplicationWindow,
    session: &Rc<Session>,
    toasts: &adw::ToastOverlay,
    title: &adw::WindowTitle,
    recent: &gio::Menu,
    thumbnail: Option<Box<dyn Fn() -> Option<Vec<u8>>>>,
    real_run: bool,
  ) -> Rc<Self> {
    let files = Rc::new(Self {
      window: window.downgrade(),
      session: Rc::clone(session),
      toasts: toasts.clone(),
      title: title.clone(),
      path: RefCell::new(None),
      autosaver: RefCell::new(None),
      autosave_writing: Cell::new(false),
      copies_original: RefCell::new(None),
      discard_copies: Arc::new(AtomicBool::new(false)),
      autosave_told: Cell::new(false),
      saving: Cell::new(false),
      thumbnail,
      closing: Cell::new(false),
      asking: Cell::new(false),
      opening: Cell::new(false),
      recent: recent.clone(),
      real_run,
    });
    files.add_actions(window);
    files.follow_session();
    if real_run {
      files.start_autosave();
      files.refresh_recent();
    }
    files
  }

  fn add_actions(self: &Rc<Self>, window: &adw::ApplicationWindow) {
    let simple: [(&str, Run); 4] = [
      ("new", Files::new_document),
      ("open", Files::open),
      ("save", Files::save),
      ("save-as", Files::save_as),
    ];
    for (name, run) in simple {
      let action = gio::SimpleAction::new(name, None);
      let files = Rc::clone(self);
      action.connect_activate(move |_, _| run(&files));
      window.add_action(&action);
    }
    let recent = gio::SimpleAction::new("open-recent", Some(glib::VariantTy::STRING));
    let files = Rc::clone(self);
    recent.connect_activate(move |_, parameter| {
      if let Some(uri) = parameter.and_then(|uri| uri.str()) {
        files.open_recent(uri);
      }
    });
    window.add_action(&recent);
  }

  /// The project file being edited, `None` for a document that was never saved.
  pub fn path(&self) -> Option<PathBuf> {
    self.path.borrow().clone()
  }

  /// The title shows the file name, the subtitle whether there are unsaved changes.
  fn follow_session(self: &Rc<Self>) {
    self.show_title();
    let files = Rc::downgrade(self);
    self.session.connect(move |_, _| {
      if let Some(files) = files.upgrade() {
        files.show_title();
      }
    });
  }

  fn show_title(&self) {
    self.title.set_title(&display_name(self.path.borrow().as_deref()));
    self
      .title
      .set_subtitle(if self.session.is_dirty() { "Unsaved changes" } else { "" });
  }

  /// Sets the file the document is saved to (and the name of recovery copies, which follows it).
  fn set_path(&self, path: Option<PathBuf>) {
    self.label_copies(path.clone());
    *self.path.borrow_mut() = path;
    self.show_title();
  }

  /// The name the autosaver notes with its copies. It is only a label: the save target is `path`.
  fn label_copies(&self, original: Option<PathBuf>) {
    if let Some(autosaver) = self.autosaver.borrow_mut().as_mut() {
      autosaver.set_original(original.clone());
    }
    *self.copies_original.borrow_mut() = original;
  }

  // ----- the unsaved-changes question -----

  /// Runs `next` when the document holds no unsaved changes, or after the user saved or discarded them. Only one
  /// question is on screen at a time; a request that comes while it is shown is dropped.
  fn confirm_discard(self: &Rc<Self>, reason: Reason, next: Next) {
    let Some(window) = self.window.upgrade() else {
      return;
    };
    if !self.session.is_dirty() {
      next();
      return;
    }
    if self.asking.replace(true) {
      return;
    }
    let files = Rc::clone(self);
    let name = display_name(self.path.borrow().as_deref());
    glib::spawn_future_local(async move {
      let answer = prompts::ask_unsaved(&window, &name, &reason).await;
      files.asking.set(false);
      files.answered(answer, next);
    });
  }

  /// Acts on the answer: a save without a file name asks for one first, and `next` follows only after it worked.
  fn answered(self: &Rc<Self>, answer: Answer, next: Next) {
    let files = Rc::clone(self);
    glib::spawn_future_local(async move {
      let saved = match answer {
        Answer::Save if files.path.borrow().is_none() => files.choose_and_save().await,
        Answer::Save => files.save_known().await,
        Answer::Discard | Answer::Cancel => false,
      };
      if proceeds(answer, || saved) {
        next();
      }
    });
  }

  /// The unsaved-changes question is on screen or has just been answered and not yet released (for the launch audit,
  /// which waits for it instead of sleeping).
  pub fn is_asking(&self) -> bool {
    self.asking.get()
  }

  /// Called by the close request of the window. Returns true when the window may close now; otherwise the question
  /// is shown and the window closes itself after the answer.
  pub fn may_close(self: &Rc<Self>) -> bool {
    if self.closing.get() || !self.session.is_dirty() {
      self.finish_session();
      return true;
    }
    let files = Rc::clone(self);
    self.confirm_discard(
      Reason::Close,
      Box::new(move || {
        files.closing.set(true);
        if let Some(window) = files.window.upgrade() {
          window.close();
        }
      }),
    );
    false
  }

  /// A clean end: the recovery copies of this session are not needed any more.
  fn finish_session(&self) {
    if let Some(autosaver) = self.autosaver.borrow_mut().as_mut() {
      report_leftover(autosaver.discard());
    } else if self.autosave_writing.get() {
      self.discard_copies.store(true, Ordering::SeqCst);
    }
  }

  // ----- new and open -----

  fn new_document(self: &Rc<Self>) {
    let files = Rc::clone(self);
    self.confirm_discard(
      Reason::New,
      Box::new(move || {
        files.session.load_document(Document::new());
        files.set_path(None);
        files.finish_session();
      }),
    );
  }

  /// Open asks nothing before the chooser: unsaved changes are asked about in `opened`, once the file is read.
  fn open(self: &Rc<Self>) {
    self.choose_and_open();
  }

  /// Opens an entry of the recent list: only local files can be read.
  fn open_recent(self: &Rc<Self>, uri: &str) {
    match gio::File::for_uri(uri).path() {
      Some(path) => self.open_path(path),
      None => self.fail(
        "The project could not be opened",
        &format!("{uri} is not a file on this computer."),
      ),
    }
  }

  fn choose_and_open(self: &Rc<Self>) {
    let (files, Some(window)) = (Rc::clone(self), self.window.upgrade()) else {
      return;
    };
    glib::spawn_future_local(async move {
      if let Some(path) = prompts::choose_open(&window).await {
        files.open_path(path);
      }
    });
  }

  /// Opens `path` (see [`Files::open_file`]) without waiting for it.
  pub fn open_path(self: &Rc<Self>, path: PathBuf) {
    let files = Rc::clone(self);
    glib::spawn_future_local(async move { files.open_file(&path).await });
  }

  /// Reads the project in the background and loads it. The reader is limited and refuses hostile files. Only one
  /// read runs at a time.
  pub async fn open_file(self: &Rc<Self>, path: &Path) {
    if self.opening.replace(true) {
      self.toast("A project is already being opened");
      return;
    }
    let source = path.to_path_buf();
    let read = crate::workers::blocking(move || read_project(&source)).await;
    self.opening.set(false);
    match read {
      Ok(Ok(project)) => self.opened(project, path.to_path_buf()),
      Ok(Err(error)) => self.open_failed(path, &error.to_string()),
      Err(_) => self.open_failed(path, "reading it failed unexpectedly"),
    }
  }

  /// The project is read. The document may have been edited meanwhile, so the unsaved-changes question is asked
  /// again; Cancel drops the result.
  fn opened(self: &Rc<Self>, project: Project, path: PathBuf) {
    let files = Rc::clone(self);
    let reason = Reason::Open(display_name(Some(&path)));
    self.confirm_discard(reason, Box::new(move || files.load(project, path)));
  }

  fn load(&self, project: Project, path: PathBuf) {
    open_project(&self.session, project);
    self.remember(&path);
    self.set_path(Some(path));
    self.finish_session();
  }

  /// A file that is gone is also removed from the recent list.
  fn open_failed(&self, path: &Path, message: &str) {
    if !path.exists() {
      self.forget(path);
    }
    self.fail("The project could not be opened", message);
  }

  // ----- save -----

  fn save(self: &Rc<Self>) {
    let files = Rc::clone(self);
    glib::spawn_future_local(async move {
      let known = files.path.borrow().clone();
      match known {
        Some(path) => {
          files.write_to(&path).await;
        }
        None => {
          files.choose_and_save().await;
        }
      }
    });
  }

  /// Saves to the file the document already has; false when it has none or writing failed.
  async fn save_known(self: &Rc<Self>) -> bool {
    let known = self.path.borrow().clone();
    match known {
      Some(path) => self.write_to(&path).await,
      None => false,
    }
  }

  fn save_as(self: &Rc<Self>) {
    let files = Rc::clone(self);
    glib::spawn_future_local(async move {
      files.choose_and_save().await;
    });
  }

  /// Asks for a file name and saves there; true only when that worked and the document is saved.
  async fn choose_and_save(self: &Rc<Self>) -> bool {
    let Some(window) = self.window.upgrade() else {
      return false;
    };
    let name = format!("{}.{}", display_name(self.path.borrow().as_deref()), PROJECT_EXTENSION);
    let Some(picked) = prompts::choose_save(&window, &name).await else {
      return false;
    };
    match self.confirmed_target(&window, picked).await {
      Some(target) => self.write_to(&target).await,
      None => false,
    }
  }

  /// The file to write: the picked name with the extension added. When the extension changed the name to one that
  /// exists, the file chooser did not ask about it, so it is asked here; `None` when the user declines.
  async fn confirmed_target(&self, window: &adw::ApplicationWindow, picked: PathBuf) -> Option<PathBuf> {
    let target = with_extension(picked.clone());
    if target == picked || !target.exists() {
      return Some(target);
    }
    prompts::ask_overwrite(window, &display_name(Some(&target)))
      .await
      .then_some(target)
  }

  /// Writes the project. What is saved is what the user sees now: it is captured on this thread, and the zip, the
  /// compression and the STEP of the model (the kernel lock) are done on a worker thread. The document counts as saved
  /// only if it did not change meanwhile; otherwise the file exists but the changes since stay unsaved, and false is
  /// returned so nothing that drops the document follows. Returns whether the document is saved now.
  pub async fn write_to(self: &Rc<Self>, path: &Path) -> bool {
    if self.saving.replace(true) {
      self.toast("A save is already running");
      return false;
    }
    let snapshot = SaveSnapshot::capture(&self.session, self.thumbnail.as_ref().and_then(|render| render()));
    let started = snapshot.serial();
    let target = path.to_path_buf();
    let written = workers::blocking(move || snapshot.write(&target)).await;
    self.saving.set(false);
    match written {
      Ok(Ok(())) => self.saved(path, started),
      Ok(Err(error)) => {
        self.fail("The project could not be saved", &error.to_string());
        false
      }
      Err(_) => {
        self.fail("The project could not be saved", "writing it stopped unexpectedly");
        false
      }
    }
  }

  fn saved(&self, path: &Path, started: u64) -> bool {
    self.remember(path);
    self.set_path(Some(path.to_path_buf()));
    let name = display_name(Some(path));
    match save_state(started, self.session.serial()) {
      SaveState::Saved => {
        self.session.mark_saved();
        self.finish_session();
        self.toast(&format!("Saved {name}"));
        true
      }
      SaveState::Changed => {
        self.toast(&format!(
          "Saved {name}, but the document changed while saving: the changes since then are not saved"
        ));
        false
      }
    }
  }

  // ----- messages -----

  fn fail(&self, heading: &str, message: &str) {
    if let Some(window) = self.window.upgrade() {
      prompts::show_error(&window, heading, message);
    }
  }

  fn toast(&self, text: &str) {
    toasts::show(&self.toasts, adw::Toast::new(text));
  }

  // ----- recent files -----

  fn remember(&self, path: &Path) {
    if self.real_run {
      gtk::RecentManager::default().add_item(&gio::File::for_path(path).uri());
      self.refresh_recent();
    }
  }

  /// Takes a file that cannot be opened out of the recent list.
  fn forget(&self, path: &Path) {
    if self.real_run {
      let removed = gtk::RecentManager::default().remove_item(&gio::File::for_path(path).uri());
      if removed.is_ok() {
        self.refresh_recent();
      }
    }
  }

  fn refresh_recent(&self) {
    self.recent.remove_all();
    let entries = recent_entries(recent_items(RECENT_LISTED));
    if entries.is_empty() {
      self
        .recent
        .append_item(&gio::MenuItem::new(Some("No recent projects"), None));
    }
    for entry in entries {
      let item = gio::MenuItem::new(Some(&entry.label), None);
      item.set_action_and_target_value(Some("win.open-recent"), Some(&entry.uri.to_variant()));
      self.recent.append_item(&item);
    }
  }

  // ----- autosave and recovery -----

  fn start_autosave(self: &Rc<Self>) {
    let Some(dir) = recovery::default_recovery_dir() else {
      self.autosave_note("there is no folder for them");
      return;
    };
    let config = AutosaveConfig {
      app_version: Some(crate::about::app_version().to_string()),
      ..AutosaveConfig::default()
    };
    match Autosaver::new(&dir, config) {
      Ok(autosaver) => *self.autosaver.borrow_mut() = Some(autosaver),
      Err(error) => self.autosave_note(&error.to_string()),
    }
    let files = Rc::downgrade(self);
    glib::timeout_add_local(AUTOSAVE_CHECK, move || match files.upgrade() {
      Some(files) => {
        glib::spawn_future_local(async move {
          let _ = files.autosave_tick().await;
        });
        glib::ControlFlow::Continue
      }
      None => glib::ControlFlow::Break,
    });
    self.offer_recovery(dir);
  }

  /// Tells the user once per session that automatic recovery copies are off or failed (they are a safety net the user
  /// would not otherwise notice missing); every message is also written to the log.
  fn autosave_note(&self, reason: &str) {
    eprintln!("daidalos: automatic recovery copies: {reason}");
    if !self.autosave_told.replace(true) {
      self.toast(&format!("Automatic recovery copies are not being made: {reason}"));
    }
  }

  /// Writes a recovery copy when one is due, on a worker thread (the copy is zipped and written there). `None` when
  /// autosave is off, busy or failed.
  async fn autosave_tick(self: &Rc<Self>) -> Option<TickOutcome> {
    if self.autosave_writing.get() {
      return None;
    }
    let mut autosaver = self.autosaver.borrow_mut().take()?;
    self.autosave_writing.set(true);
    let document = self.session.document();
    let assets = self.session.assets().for_document(&document);
    let dirty = self.session.is_dirty();
    let discard = Arc::clone(&self.discard_copies);
    let ran = workers::blocking(move || {
      let result = autosaver.tick(&document, &assets, dirty, Instant::now());
      if discard.swap(false, Ordering::SeqCst) {
        report_leftover(autosaver.discard());
      }
      (autosaver, result)
    })
    .await;
    self.autosave_writing.set(false);
    let Ok((mut autosaver, result)) = ran else {
      self.autosave_note("writing a copy stopped unexpectedly");
      return None;
    };
    autosaver.set_original(self.copies_original.borrow().clone());
    if self.discard_copies.swap(false, Ordering::SeqCst) {
      report_leftover(autosaver.discard());
    }
    *self.autosaver.borrow_mut() = Some(autosaver);
    match result {
      Ok(outcome) => Some(outcome),
      Err(error) => {
        self.autosave_note(&error.to_string());
        None
      }
    }
  }

  /// Looks for copies left by a crashed session and offers to restore the newest one.
  fn offer_recovery(self: &Rc<Self>, dir: PathBuf) {
    let Some(window) = self.window.upgrade() else {
      return;
    };
    let mut found = recovery::find_recoverable(&dir).unwrap_or_default();
    found.sort_by_key(|file| file.saved_at);
    let Some(newest) = found.pop() else {
      return;
    };
    let (files, count) = (Rc::clone(self), found.len() + 1);
    glib::spawn_future_local(async move {
      let answer = prompts::ask_recovery(&window, count, newest.original_path.as_deref()).await;
      files.recovery_answered(answer, &newest, &dir).await;
    });
  }

  /// Copies are deleted only on an explicit Discard, or after Recover worked and the recovered document has a copy of
  /// its own. Closing the dialog and a failed recovery keep everything.
  async fn recovery_answered(self: &Rc<Self>, answer: RecoveryAnswer, newest: &RecoverableFile, dir: &Path) {
    match answer {
      RecoveryAnswer::Discard => discard_all(dir),
      RecoveryAnswer::Recover if self.recover(newest).await => discard_all(dir),
      RecoveryAnswer::Recover | RecoveryAnswer::Later => {}
    }
  }

  /// Loads the copy as an unsaved document without a file name (the original path is only a hint: it may be gone,
  /// moved or someone else's) and writes a recovery copy of it at once. True when both worked, so the older copies
  /// are not needed any more. When the tick is skipped (autosave off, a failed write or no copy due) this returns
  /// false and the older copies are kept.
  async fn recover(self: &Rc<Self>, file: &RecoverableFile) -> bool {
    let source = file.path.clone();
    let read = workers::blocking(move || recovery::recover(&source)).await;
    let read = match read {
      Ok(read) => read.map_err(|error| error.to_string()),
      Err(_) => Err("reading it stopped unexpectedly".to_string()),
    };
    match read {
      Ok(project) => {
        self.session.load_project(
          project.document,
          daidalos_io::import::AssetStore::from_assets(project.assets),
          true,
        );
        self.set_path(None);
        self.label_copies(file.original_path.as_deref().map(PathBuf::from));
        self.show_recovered(file.original_path.as_deref());
        matches!(self.autosave_tick().await, Some(TickOutcome::Written(_)))
      }
      Err(message) => {
        self.fail("The copy could not be recovered", &message);
        false
      }
    }
  }

  fn show_recovered(&self, original: Option<&str>) {
    let was = original.map_or_else(String::new, |path| format!(" of {path}"));
    self.toast(&format!("Recovered the automatic copy{was}; use Save As to keep it"));
  }
}

/// Removes every recovery copy of sessions that are gone (after the offer was answered).
fn discard_all(dir: &Path) {
  for file in recovery::find_recoverable(dir).unwrap_or_default() {
    report_leftover(recovery::delete_recovery(&file.path));
  }
}

fn report_leftover<E: std::fmt::Display>(result: Result<(), E>) {
  if let Err(error) = result {
    eprintln!("daidalos: recovery copy not removed: {error}");
  }
}

/// The newest local project files of the recent list as `(uri, base name)`. Only the entry's own data is read: no
/// file is looked at (that would block the window on a slow disk); a file that is gone is dropped when opening it fails.
fn recent_items(limit: usize) -> Vec<(String, Option<String>)> {
  let suffix = format!(".{PROJECT_EXTENSION}");
  let mut items: Vec<gtk::RecentInfo> = gtk::RecentManager::default()
    .items()
    .into_iter()
    .filter(|item| item.is_local() && item.uri().to_lowercase().ends_with(&suffix))
    .collect();
  items.sort_by_key(|item| std::cmp::Reverse(item.modified().to_unix()));
  items
    .into_iter()
    .take(limit)
    .map(|item| {
      let uri = item.uri().to_string();
      let name = gio::File::for_uri(&uri)
        .basename()
        .map(|name| name.to_string_lossy().into_owned());
      (uri, name)
    })
    .collect()
}
