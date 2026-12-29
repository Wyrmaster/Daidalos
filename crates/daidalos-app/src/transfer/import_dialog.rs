//! The import dialog (AC-10.4): the file has been read already, so the dialog shows what it holds, offers the unit
//! (mm, cm, m, in) and shows the detected size in mm before the user accepts. Changing the unit changes the size at once
//! (nothing is read again).

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use daidalos_io::import::ImportPreview;

use super::import_draft::{self, Summary, UNITS};

/// What the dialog hands back when the user presses Import: the file with the chosen unit.
type Accept = Box<dyn Fn(ImportPreview)>;

struct Rows {
  format: adw::ActionRow,
  unit: adw::ComboRow,
  size: adw::ActionRow,
  bodies: adw::ActionRow,
  warnings: gtk::Label,
  import: gtk::Button,
}

pub struct ImportDialog {
  pub dialog: adw::Dialog,
  /// The file; taken out when it is handed back.
  preview: RefCell<Option<ImportPreview>>,
  rows: Rows,
  on_import: Accept,
  me: Weak<ImportDialog>,
}

thread_local! {
  /// The open dialog; it is kept alive here until it closes.
  static OPEN: RefCell<Option<Rc<ImportDialog>>> = const { RefCell::new(None) };
}

fn info_row(title: &str) -> adw::ActionRow {
  let row = adw::ActionRow::new();
  row.set_title(title);
  row.set_subtitle_selectable(true);
  row.add_css_class("property");
  row
}

impl ImportDialog {
  /// Builds the dialog without showing it; `on_import` gets the file when Import is pressed (the dialog closes first).
  pub fn new(preview: ImportPreview, on_import: impl Fn(ImportPreview) + 'static) -> Rc<Self> {
    let unit = adw::ComboRow::new();
    unit.set_title("Unit of the file");
    let labels: Vec<&str> = UNITS.iter().map(|unit| unit.name()).collect();
    unit.set_model(Some(&gtk::StringList::new(&labels)));
    unit.set_selected(import_draft::unit_index(preview.unit()) as u32);
    let rows = Rows {
      format: info_row("Format"),
      unit,
      size: info_row("Detected size"),
      bodies: info_row("Bodies"),
      warnings: gtk::Label::new(None),
      import: gtk::Button::with_label("Import"),
    };
    let dialog = Rc::new_cyclic(|me| Self {
      dialog: adw::Dialog::new(),
      preview: RefCell::new(Some(preview)),
      rows,
      on_import: Box::new(on_import),
      me: me.clone(),
    });
    dialog.build();
    dialog
  }

  /// Shows the dialog over `parent`.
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
    self.dialog.set_title("Import");
    self.dialog.set_content_width(480);
    let cancel = gtk::Button::with_label("Cancel");
    self.rows.import.add_css_class("suggested-action");
    let header = adw::HeaderBar::new();
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);
    header.pack_start(&cancel);
    header.pack_end(&self.rows.import);
    let group = adw::PreferencesGroup::new();
    group.add(&self.rows.format);
    group.add(&self.rows.unit);
    group.add(&self.rows.size);
    group.add(&self.rows.bodies);
    self.rows.warnings.add_css_class("warning");
    self.rows.warnings.set_xalign(0.0);
    self.rows.warnings.set_wrap(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.append(&group);
    body.append(&self.rows.warnings);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&body));
    self.dialog.set_child(Some(&toolbar));
    self.dialog.set_default_widget(Some(&self.rows.import));
    self.connect(&cancel);
    self.refresh();
  }

  fn connect(self: &Rc<Self>, cancel: &gtk::Button) {
    let weak = self.me.clone();
    cancel.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.dismiss());
    });
    let weak = self.me.clone();
    self.rows.import.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.press_import());
    });
    let weak = self.me.clone();
    self.rows.unit.connect_selected_notify(move |row| {
      weak
        .upgrade()
        .inspect(|dialog| dialog.set_unit(import_draft::unit_at(row.selected() as usize)));
    });
  }

  fn set_unit(&self, unit: daidalos_model::expr::Unit) {
    if let Some(preview) = self.preview.borrow_mut().as_mut() {
      // The unit is a length from the drop-down, so the preview accepts it; if it ever does not, the old unit stays and
      // the dialog keeps showing it.
      if let Err(error) = preview.set_unit(unit) {
        eprintln!("daidalos: the unit was not changed: {error}");
      }
    }
    self.refresh();
  }

  /// The texts of the file in the chosen unit; `None` once the file was handed back.
  pub fn summary(&self) -> Option<Summary> {
    self.preview.borrow().as_ref().map(import_draft::summarize)
  }

  fn refresh(&self) {
    let preview = self.preview.borrow();
    let Some(preview) = preview.as_ref() else {
      return;
    };
    let summary = import_draft::summarize(preview);
    self.rows.format.set_subtitle(&summary.format);
    self.rows.unit.set_visible(summary.unit_applies);
    self.rows.unit.set_subtitle("What the numbers in the file mean");
    let size = match &summary.in_unit {
      Some(in_unit) => format!("{}\n{in_unit}", summary.size),
      None => summary.size.clone(),
    };
    let size = import_draft::declared_unit_note(preview).map_or(size.clone(), |note| format!("{size}\n{note}"));
    self.rows.size.set_subtitle(&size);
    self.rows.bodies.set_subtitle(&summary.bodies.join("\n"));
    self.rows.warnings.set_text(&summary.warnings.join("\n"));
    self.rows.warnings.set_visible(!summary.warnings.is_empty());
  }

  /// Import: the dialog closes and the file goes to the callback.
  pub fn press_import(&self) {
    let preview = self.preview.borrow_mut().take();
    if let Some(preview) = preview {
      self.dismiss();
      (self.on_import)(preview);
    }
  }

  // ----- what the smoke run reads and does -----

  /// Picks the unit at drop-down position `index` the way a user does.
  pub fn pick_unit(&self, index: u32) {
    self.rows.unit.set_selected(index);
  }

  /// What the size row shows.
  pub fn size_shown(&self) -> String {
    self
      .rows
      .size
      .subtitle()
      .map(|text| text.to_string())
      .unwrap_or_default()
  }

  /// Whether the unit drop-down is shown.
  pub fn unit_shown(&self) -> bool {
    self.rows.unit.is_visible()
  }
}
