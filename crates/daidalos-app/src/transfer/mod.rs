//! Export and import of 3D files (T-43): `win.export` (STL, 3MF, STEP with a mesh quality, FR-7) and `win.import`
//! (STEP, STL, 3MF with a unit and the detected size, FR-10). `export_draft.rs` and `import_draft.rs` are the plain
//! data behind the dialogs (`export_dialog.rs`, `import_dialog.rs`); this file runs the steps: dialog, file chooser, the
//! work on a background thread, the warnings and the result.
//!
//! Export works on the model snapshot (`Session::current_model`, only while no rebuild runs or waits), so the document
//! can change meanwhile; the kernel lock is taken by the pipeline per body, never across a dialog. Import reads and
//! checks the file in the background (the STEP reader runs in its own process), shows the dialog and then changes the
//! document with one `Session::edit`.

mod busy;
pub mod export_dialog;
pub mod export_draft;
pub mod import_dialog;
pub mod import_draft;
mod prompts;
mod text;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use daidalos_io::export::{ExportHooks, ExportReport, PreparedExport, prepare_export};
use daidalos_io::import::{ImportOptions, ImportPreview, analyze_import_file};
use daidalos_model::expr::Unit;
use gtk::{gio, glib};

use crate::files::Files;
use crate::session::{EditError, Session};
use crate::toasts;
use crate::viewport::selection::SelectionStore;
use busy::{Busy, BusyFlag};
use export_dialog::{ExportDialog, ExportInputs};
use export_draft::{ExportRequest, selected_bodies, suggested_name, warning_text};
use import_dialog::ImportDialog;

/// The claim on the busy flag, parked in a dialog until the user accepts it.
type Slot = Rc<RefCell<Option<Busy>>>;

/// Export and import of one window.
pub struct Transfer {
  window: glib::WeakRef<adw::ApplicationWindow>,
  session: Rc<Session>,
  files: Option<Rc<Files>>,
  selection: Rc<SelectionStore>,
  toasts: adw::ToastOverlay,
  /// A flow (dialog, chooser, background work) is under way: another one waits for it to end.
  busy: BusyFlag,
}

impl Transfer {
  /// Builds the handling of `window` and installs `win.export` and `win.import`.
  pub fn install(
    window: &adw::ApplicationWindow,
    session: &Rc<Session>,
    files: Option<Rc<Files>>,
    selection: &Rc<SelectionStore>,
    toasts: &adw::ToastOverlay,
  ) -> Rc<Self> {
    let transfer = Rc::new(Self {
      window: window.downgrade(),
      session: Rc::clone(session),
      files,
      selection: Rc::clone(selection),
      toasts: toasts.clone(),
      busy: BusyFlag::default(),
    });
    let export = gio::SimpleAction::new("export", None);
    let this = Rc::clone(&transfer);
    export.connect_activate(move |_, _| this.open_export());
    window.add_action(&export);
    let import = gio::SimpleAction::new("import", None);
    let this = Rc::clone(&transfer);
    import.connect_activate(move |_, _| this.choose_import());
    window.add_action(&import);
    transfer
  }

  fn toast(&self, text: &str) {
    toasts::show(&self.toasts, adw::Toast::new(text));
  }

  fn fail(&self, heading: &str, message: &str) {
    if let Some(window) = self.window.upgrade() {
      prompts::show_error(&window, heading, message);
    }
  }

  /// Takes the busy flag for a whole flow; tells the user when another one is under way.
  fn claim(&self) -> Option<Busy> {
    let claim = self.busy.claim();
    if claim.is_none() {
      self.toast("Another export or import is still under way");
    }
    claim
  }

  // ----- export -----

  /// What the export dialog is opened with.
  pub fn export_inputs(&self) -> ExportInputs {
    ExportInputs {
      document: self.session.document(),
      selected: selected_bodies(&self.selection.items()),
    }
  }

  fn open_export(self: &Rc<Self>) {
    let (Some(window), Some(busy)) = (self.window.upgrade(), self.claim()) else {
      return;
    };
    // The claim stays in the dialog until Export is pressed; a dismissed dialog drops it and frees the flag.
    let slot: Slot = Rc::new(RefCell::new(Some(busy)));
    let this = Rc::clone(self);
    let dialog = ExportDialog::new(self.export_inputs(), move |request| {
      if let Some(busy) = slot.borrow_mut().take() {
        this.choose_and_export(request, busy);
      }
    });
    dialog.present(&window);
  }

  /// The file chooser, then the export. A name typed without an extension gets the one of the format (and the
  /// replace question the chooser could not ask). The model must be up to date before the user is asked for a file.
  fn choose_and_export(self: &Rc<Self>, request: ExportRequest, busy: Busy) {
    let (this, Some(window)) = (Rc::clone(self), self.window.upgrade()) else {
      return;
    };
    if self.session.current_model().is_none() {
      self.fail("The export is not possible yet", WAIT_FOR_REBUILD);
      return;
    }
    let format = request.draft.format;
    let name = suggested_name(self.files.as_ref().and_then(|files| files.path()).as_deref(), format);
    glib::spawn_future_local(async move {
      let _busy = busy;
      let Some(picked) = prompts::choose_export(&window, &name, format).await else {
        return;
      };
      let (target, added) = prompts::with_extension(picked, format.extension());
      if added && target.exists() && !prompts::ask_overwrite(&window, &file_name(&target)).await {
        return;
      }
      let project = this.files.as_ref().and_then(|files| files.path());
      if project.is_some_and(|project| export_draft::is_same_file(&project, &target)) {
        this.fail(
          "The export was not done",
          "The file is the open project. Choose another name, so the project is not overwritten.",
        );
        return;
      }
      this.export_interactive(&window, &request, &target).await;
    });
  }

  /// Prepares the export, shows what it found (open meshes, skipped bodies) and writes the file when the user goes on.
  async fn export_interactive(&self, window: &adw::ApplicationWindow, request: &ExportRequest, path: &Path) {
    match self.export_checked(window, request, path).await {
      Ok(Some(report)) => self.toast(&export_draft::done_text(&report, &file_name(path))),
      Ok(None) => {}
      Err(message) => self.fail("The export failed", &message),
    }
  }

  async fn export_checked(
    &self,
    window: &adw::ApplicationWindow,
    request: &ExportRequest,
    path: &Path,
  ) -> Result<Option<ExportReport>, String> {
    let working = adw::Toast::new("Exporting\u{2026}");
    working.set_timeout(0);
    toasts::show(&self.toasts, working.clone());
    let prepared = self.prepare(request).await;
    working.dismiss();
    let prepared = prepared?;
    if !prepared.report().warnings().is_empty()
      && !prompts::ask_export_anyway(window, &warning_text(prepared.report())).await
    {
      return Ok(None);
    }
    write(prepared, path).await.map(Some)
  }

  /// Makes the triangles (or collects the solids) of the chosen bodies in the background and checks them. Only the
  /// state of the last finished rebuild can be exported. The bodies are those selected when the dialog was opened.
  pub async fn prepare(&self, request: &ExportRequest) -> Result<PreparedExport, String> {
    let model = self.session.current_model().ok_or(WAIT_FOR_REBUILD)?;
    let group = request.group(&self.session.document());
    let options = request.draft.options()?;
    crate::workers::blocking(move || prepare_export(&model, &group, &options, &mut ExportHooks::none()))
      .await
      .map_err(|_| "The export stopped unexpectedly.".to_string())?
      .map_err(|error| error.to_string())
  }

  // ----- import -----

  fn choose_import(self: &Rc<Self>) {
    let (this, Some(window), Some(busy)) = (Rc::clone(self), self.window.upgrade(), self.claim()) else {
      return;
    };
    glib::spawn_future_local(async move {
      if let Some(path) = prompts::choose_import(&window).await {
        this.read_and_show(&window, &path, busy).await;
      }
    });
  }

  /// Reads the file in the background and shows the import dialog, which keeps the claim until Import is pressed. A
  /// file that cannot be read is reported instead.
  async fn read_and_show(self: &Rc<Self>, window: &adw::ApplicationWindow, path: &Path, busy: Busy) {
    match read_import(path, Unit::Mm).await {
      Ok(preview) => {
        let slot: Slot = Rc::new(RefCell::new(Some(busy)));
        let this = Rc::clone(self);
        ImportDialog::new(preview, move |preview| {
          this.import_later(preview, slot.borrow_mut().take());
        })
        .present(window);
      }
      Err(message) => self.fail("The file could not be imported", &message),
    }
  }

  /// Imports the file in the background without waiting for it; `busy` is held until it is done.
  pub fn import_later(self: &Rc<Self>, preview: ImportPreview, busy: Option<Busy>) {
    let this = Rc::clone(self);
    glib::spawn_future_local(async move {
      let _busy = busy;
      this.import_background(preview).await;
    });
  }

  /// Puts the file into the document as one undo step and tells the user. The heavy part (the kernel, the mesh files)
  /// runs on a copy of the document in the background; the copy replaces the document only when nothing changed
  /// meanwhile, otherwise the result is dropped and the user is told.
  pub async fn import_background(&self, preview: ImportPreview) -> bool {
    let started = self.session.serial();
    let (base, store) = (self.session.document(), self.session.assets());
    let made = crate::workers::blocking(move || import_draft::prepare(&base, &store, &preview)).await;
    let committed = match made {
      Ok(Ok(prepared)) => import_draft::commit(&self.session, started, prepared),
      Ok(Err(error)) => Err(error),
      Err(_) => Err(EditError("The import stopped unexpectedly.".to_string())),
    };
    match committed {
      Ok(report) => {
        self.toast(&import_draft::done_text(&report));
        true
      }
      Err(error) => {
        self.fail("The file could not be imported", &error.0);
        false
      }
    }
  }
}

/// What the user is told when the model is not up to date.
const WAIT_FOR_REBUILD: &str = "The model is being rebuilt. Wait until it is finished, then export.";

/// Writes a prepared export to `path` (atomically) in the background and returns what it contains.
pub async fn write(prepared: PreparedExport, path: &Path) -> Result<ExportReport, String> {
  let target = path.to_path_buf();
  crate::workers::blocking(move || {
    prepared
      .write_file(&target, &mut ExportHooks::none())
      .map(|()| prepared.into_report())
  })
  .await
  .map_err(|_| "The export stopped unexpectedly.".to_string())?
  .map_err(|error| error.to_string())
}

/// Reads and checks an import file in the background (the STEP reader runs in its own process).
pub async fn read_import(path: &Path, unit: Unit) -> Result<ImportPreview, String> {
  let source: PathBuf = path.to_path_buf();
  let options = ImportOptions {
    unit,
    ..ImportOptions::default()
  };
  crate::workers::blocking(move || analyze_import_file(&source, &options))
    .await
    .map_err(|_| "Reading the file stopped unexpectedly.".to_string())?
    .map_err(|error| error.to_string())
}

fn file_name(path: &Path) -> String {
  path
    .file_name()
    .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}
