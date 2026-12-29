//! The export dialog: format, which bodies, mesh quality (AC-7.1, AC-7.2, AC-7.4). The choices live in an
//! [`ExportDraft`]; Export is possible only while the draft checks out. The file chooser and the export itself follow
//! in `mod.rs`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use adw::prelude::*;
use daidalos_model::document::{BodyId, Document};

use super::export_draft::{ExportDraft, ExportRequest, FORMATS, QUALITIES, Scope};

/// What the dialog is opened with: the document as it is now and the bodies the selection touches.
pub struct ExportInputs {
  pub document: Arc<Document>,
  pub selected: Vec<BodyId>,
}

/// What the dialog hands back when the user presses Export.
type Accept = Box<dyn Fn(ExportRequest)>;

struct Rows {
  format: adw::ComboRow,
  scope: adw::ComboRow,
  quality: adw::ComboRow,
  deviation: adw::EntryRow,
  angle: adw::EntryRow,
  mesh: adw::PreferencesGroup,
  problem: gtk::Label,
  export: gtk::Button,
}

pub struct ExportDialog {
  pub dialog: adw::Dialog,
  inputs: ExportInputs,
  draft: RefCell<ExportDraft>,
  rows: Rows,
  on_export: Accept,
  me: Weak<ExportDialog>,
}

thread_local! {
  /// The open dialog; it is kept alive here until it closes.
  static OPEN: RefCell<Option<Rc<ExportDialog>>> = const { RefCell::new(None) };
}

fn combo(title: &str, labels: &[String]) -> adw::ComboRow {
  let row = adw::ComboRow::new();
  row.set_title(title);
  let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
  row.set_model(Some(&gtk::StringList::new(&labels)));
  row
}

fn entry(title: &str, text: &str) -> adw::EntryRow {
  let row = adw::EntryRow::new();
  row.set_title(title);
  row.set_text(text);
  row
}

impl ExportDialog {
  /// Builds the dialog without showing it; `on_export` gets the draft when Export is pressed (the dialog closes first).
  pub fn new(inputs: ExportInputs, on_export: impl Fn(ExportRequest) + 'static) -> Rc<Self> {
    let draft = ExportDraft::new(!inputs.selected.is_empty());
    let scope_labels = [
      format!("Selected bodies ({})", Self::count(&inputs, &draft, Scope::Selected)),
      format!("All visible bodies ({})", Self::count(&inputs, &draft, Scope::Visible)),
    ];
    let format_labels: Vec<String> = FORMATS.iter().map(|format| format.label().to_string()).collect();
    let quality_labels: Vec<String> = QUALITIES.iter().map(|quality| quality.label()).collect();
    let rows = Rows {
      format: combo("Format", &format_labels),
      scope: combo("Bodies", &scope_labels),
      quality: combo("Mesh quality", &quality_labels),
      deviation: entry("Deviation (mm)", &draft.deviation),
      angle: entry("Angle (degrees)", &draft.angle),
      mesh: adw::PreferencesGroup::new(),
      problem: gtk::Label::new(None),
      export: gtk::Button::with_label("Export…"),
    };
    rows.scope.set_selected(u32::from(draft.scope == Scope::Visible));
    rows.quality.set_selected(1);
    let dialog = Rc::new_cyclic(|me| Self {
      dialog: adw::Dialog::new(),
      inputs,
      draft: RefCell::new(draft),
      rows,
      on_export: Box::new(on_export),
      me: me.clone(),
    });
    dialog.build();
    dialog
  }

  fn count(inputs: &ExportInputs, draft: &ExportDraft, scope: Scope) -> usize {
    ExportDraft { scope, ..draft.clone() }
      .bodies(&inputs.document, &inputs.selected)
      .len()
  }

  /// Shows the dialog over `parent`; a second call while it is open brings the open one back.
  pub fn present(self: &Rc<Self>, parent: &impl IsA<gtk::Widget>) {
    if let Some(open) = Self::open() {
      open.dialog.present(Some(parent));
      return;
    }
    OPEN.with_borrow_mut(|open| *open = Some(Rc::clone(self)));
    self.dialog.connect_closed({
      let closing = self.me.clone();
      move |_| OPEN.with_borrow_mut(|open| crate::dialog_slot::forget(open, &closing))
    });
    self.dialog.present(Some(parent));
  }

  /// Closes the dialog and forgets it at once. libadwaita 1.5 does not emit `closed` for a dialog that is closed
  /// before its opening animation has run, so the handle must not wait for that signal.
  pub fn dismiss(&self) {
    self.dialog.close();
    OPEN.with_borrow_mut(|open| crate::dialog_slot::forget(open, &self.me));
  }

  /// The dialog that is open, if any.
  pub fn open() -> Option<Rc<Self>> {
    OPEN.with_borrow(Clone::clone)
  }

  fn build(self: &Rc<Self>) {
    self.dialog.set_title("Export");
    self.dialog.set_content_width(460);
    let cancel = gtk::Button::with_label("Cancel");
    self.rows.export.add_css_class("suggested-action");
    let header = adw::HeaderBar::new();
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);
    header.pack_start(&cancel);
    header.pack_end(&self.rows.export);
    let file = adw::PreferencesGroup::new();
    file.add(&self.rows.format);
    file.add(&self.rows.scope);
    let mesh = &self.rows.mesh;
    mesh.set_title("Mesh");
    mesh.set_description(Some(
      "The surfaces are written as triangles. Finer quality makes smoother curves and larger files.",
    ));
    mesh.add(&self.rows.quality);
    mesh.add(&self.rows.deviation);
    mesh.add(&self.rows.angle);
    self.rows.problem.add_css_class("error");
    self.rows.problem.set_xalign(0.0);
    self.rows.problem.set_wrap(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.append(&file);
    body.append(mesh);
    body.append(&self.rows.problem);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&body));
    self.dialog.set_child(Some(&toolbar));
    self.dialog.set_default_widget(Some(&self.rows.export));
    self.connect(&cancel);
    self.refresh();
  }
}

impl ExportDialog {
  fn connect(self: &Rc<Self>, cancel: &gtk::Button) {
    let weak = self.me.clone();
    cancel.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.dismiss());
    });
    let weak = self.me.clone();
    self.rows.export.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.press_export());
    });
    self.connect_choices();
    for (row, set) in [
      (&self.rows.deviation, set_deviation as fn(&mut ExportDraft, String)),
      (&self.rows.angle, set_angle),
    ] {
      let weak = self.me.clone();
      row.connect_changed(move |row| {
        weak
          .upgrade()
          .inspect(|dialog| dialog.edit(|draft| set(draft, row.text().to_string())));
      });
    }
  }

  /// The three drop-downs write their choice into the draft.
  fn connect_choices(self: &Rc<Self>) {
    let weak = self.me.clone();
    self.rows.format.connect_selected_notify(move |row| {
      let format = FORMATS.get(row.selected() as usize).copied();
      weak
        .upgrade()
        .inspect(|dialog| dialog.edit(|draft| draft.format = format.unwrap_or(draft.format)));
    });
    let weak = self.me.clone();
    self.rows.scope.connect_selected_notify(move |row| {
      let scope = if row.selected() == 0 {
        Scope::Selected
      } else {
        Scope::Visible
      };
      weak
        .upgrade()
        .inspect(|dialog| dialog.edit(|draft| draft.scope = scope));
    });
    let weak = self.me.clone();
    self.rows.quality.connect_selected_notify(move |row| {
      let quality = QUALITIES.get(row.selected() as usize).copied();
      weak
        .upgrade()
        .inspect(|dialog| dialog.edit(|draft| draft.quality = quality.unwrap_or(draft.quality)));
    });
  }

  fn edit(&self, change: impl FnOnce(&mut ExportDraft)) {
    change(&mut self.draft.borrow_mut());
    self.refresh();
  }

  /// Shows only the rows the format uses and whether Export is possible.
  fn refresh(&self) {
    let draft = self.draft.borrow();
    self.rows.mesh.set_visible(draft.uses_quality());
    self.rows.deviation.set_visible(draft.is_custom());
    self.rows.angle.set_visible(draft.is_custom());
    let checked = draft.check(&self.inputs.document, &self.inputs.selected);
    self
      .rows
      .problem
      .set_text(checked.as_ref().err().map_or("", String::as_str));
    self.rows.problem.set_visible(checked.is_err());
    self.rows.export.set_sensitive(checked.is_ok());
  }

  fn press_export(&self) {
    let draft = self.draft.borrow().clone();
    if draft.check(&self.inputs.document, &self.inputs.selected).is_ok() {
      self.dismiss();
      (self.on_export)(ExportRequest {
        draft,
        selected: self.inputs.selected.clone(),
      });
    }
  }

  // ----- what the smoke run reads and does -----

  /// The choices as they stand in the dialog.
  pub fn draft(&self) -> ExportDraft {
    self.draft.borrow().clone()
  }

  /// Picks the entry `index` of the format, bodies or quality drop-down the way a user does.
  pub fn pick(&self, row: PickRow, index: u32) {
    match row {
      PickRow::Format => self.rows.format.set_selected(index),
      PickRow::Scope => self.rows.scope.set_selected(index),
      PickRow::Quality => self.rows.quality.set_selected(index),
    }
  }

  /// Types into the custom deviation field.
  pub fn type_deviation(&self, text: &str) {
    self.rows.deviation.set_text(text);
  }

  /// Whether Export is possible, and the problem line when it is not.
  pub fn state(&self) -> (bool, Option<String>) {
    let problem = self
      .rows
      .problem
      .is_visible()
      .then(|| self.rows.problem.text().to_string());
    (self.rows.export.is_sensitive(), problem)
  }

  /// Which parts of the dialog are shown: the mesh group and the custom number fields.
  pub fn shown(&self) -> (bool, bool) {
    (self.rows.mesh.is_visible(), self.rows.deviation.is_visible())
  }
}

/// A drop-down of the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickRow {
  Format,
  Scope,
  Quality,
}

fn set_deviation(draft: &mut ExportDraft, text: String) {
  draft.deviation = text;
}

fn set_angle(draft: &mut ExportDraft, text: String) {
  draft.angle = text;
}
