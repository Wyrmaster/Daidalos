//! The widgets of the Parameters dialog: a header with Cancel and Apply, one row per parameter and "Add Parameter".
//! Typing re-checks every row at once (`draft::check`), Apply is possible only while no row has a problem and
//! something changed, and it is one session edit (one undo step).

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use daidalos_model::expr::Unit;

use super::draft::{self, Draft, RowCheck, UNITS, Value};
use crate::session::Session;

/// How many characters wide the fields are.
const NAME_CHARS: i32 = 14;
const VALUE_CHARS: i32 = 14;
const COMMENT_CHARS: i32 = 18;

/// One row of the table.
struct RowWidgets {
  root: gtk::Box,
  name: gtk::Entry,
  expression: gtk::Entry,
  value: gtk::Label,
  unit: gtk::DropDown,
  comment: gtk::Entry,
  problem: gtk::Label,
}

pub struct ParametersDialog {
  pub dialog: adw::Dialog,
  session: Rc<Session>,
  drafts: RefCell<Vec<Draft>>,
  rows: RefCell<Vec<RowWidgets>>,
  list: gtk::Box,
  apply: gtk::Button,
  empty: adw::StatusPage,
  warning: gtk::Label,
  me: Weak<ParametersDialog>,
}

thread_local! {
  /// The open dialog; it is kept alive here until it closes.
  static OPEN: RefCell<Option<Rc<ParametersDialog>>> = const { RefCell::new(None) };
}

fn entry(chars: i32, placeholder: &str) -> gtk::Entry {
  let entry = gtk::Entry::new();
  entry.set_width_chars(chars);
  entry.set_placeholder_text(Some(placeholder));
  entry
}

fn unit_drop_down() -> gtk::DropDown {
  let labels: Vec<&str> = UNITS.iter().map(|unit| draft::unit_label(*unit)).collect();
  let drop_down = gtk::DropDown::from_strings(&labels);
  drop_down.set_valign(gtk::Align::Start);
  drop_down
}

fn problem_label() -> gtk::Label {
  let label = gtk::Label::new(None);
  label.add_css_class("error");
  label.add_css_class("caption");
  label.set_xalign(0.0);
  label.set_wrap(true);
  label.set_visible(false);
  label
}

impl ParametersDialog {
  /// Opens the dialog over `parent`; a second call while it is open brings the open one back.
  pub fn present(session: &Rc<Session>, parent: &impl IsA<gtk::Widget>) -> Rc<Self> {
    if let Some(open) = Self::open() {
      open.dialog.present(Some(parent));
      return open;
    }
    let dialog = Rc::new_cyclic(|me| Self {
      dialog: adw::Dialog::new(),
      session: Rc::clone(session),
      drafts: RefCell::new(draft::drafts_of(&session.document())),
      rows: RefCell::default(),
      list: gtk::Box::new(gtk::Orientation::Vertical, 6),
      apply: gtk::Button::with_label("Apply"),
      empty: adw::StatusPage::new(),
      warning: gtk::Label::new(None),
      me: me.clone(),
    });
    dialog.build();
    OPEN.with_borrow_mut(|open| *open = Some(Rc::clone(&dialog)));
    dialog.dialog.connect_closed({
      let closing = dialog.me.clone();
      move |_| OPEN.with_borrow_mut(|open| crate::dialog_slot::forget(open, &closing))
    });
    dialog.dialog.present(Some(parent));
    dialog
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
    self.dialog.set_title("Parameters");
    self.dialog.set_content_width(900);
    self.dialog.set_content_height(420);
    let cancel = gtk::Button::with_label("Cancel");
    self.apply.add_css_class("suggested-action");
    let header = adw::HeaderBar::new();
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);
    header.pack_start(&cancel);
    header.pack_end(&self.apply);
    let add = gtk::Button::with_label("Add Parameter");
    add.set_halign(gtk::Align::Start);
    add.set_margin_start(12);
    add.set_margin_bottom(12);
    self.empty.set_title("No Parameters");
    self.empty.set_description(Some(
      "A parameter is a named value, such as width = 40 mm. Use its name in any field that takes a number.",
    ));
    self.empty.add_css_class("compact");
    self.list.set_margin_start(12);
    self.list.set_margin_end(12);
    self.list.set_margin_top(6);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&column_titles());
    content.append(&self.list);
    content.append(&self.empty);
    let scrolled = gtk::ScrolledWindow::builder().vexpand(true).child(&content).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    self.warning.add_css_class("warning");
    self.warning.set_xalign(0.0);
    self.warning.set_wrap(true);
    self.warning.set_margin_start(12);
    self.warning.set_margin_end(12);
    self.warning.set_visible(false);
    body.append(&scrolled);
    body.append(&self.warning);
    body.append(&add);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&body));
    self.dialog.set_child(Some(&toolbar));
    self.dialog.set_default_widget(Some(&self.apply));
    self.connect_buttons(&cancel, &add);
    self.rebuild_rows();
  }

  fn connect_buttons(self: &Rc<Self>, cancel: &gtk::Button, add: &gtk::Button) {
    let weak = self.me.clone();
    cancel.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.dismiss());
    });
    let weak = self.me.clone();
    add.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.add_row());
    });
    let weak = self.me.clone();
    self.apply.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.press_apply());
    });
  }

  // ----- rows -----

  fn rebuild_rows(self: &Rc<Self>) {
    while let Some(child) = self.list.first_child() {
      self.list.remove(&child);
    }
    self.rows.borrow_mut().clear();
    let count = self.drafts.borrow().len();
    for index in 0..count {
      let row = self.build_row(index);
      self.list.append(&row.root);
      self.rows.borrow_mut().push(row);
    }
    self.empty.set_visible(count == 0);
    self.recheck();
  }

  fn build_row(self: &Rc<Self>, index: usize) -> RowWidgets {
    let draft = self.drafts.borrow()[index].clone();
    let name = entry(NAME_CHARS, "name");
    name.set_text(&draft.name);
    let expression = entry(10, "expression, e.g. 40 mm or width / 2");
    expression.set_hexpand(true);
    expression.set_text(&draft.expression);
    let value = gtk::Label::new(None);
    value.set_width_chars(VALUE_CHARS);
    value.set_xalign(0.0);
    value.set_valign(gtk::Align::Center);
    value.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let unit = unit_drop_down();
    unit.set_selected(UNITS.iter().position(|candidate| *candidate == draft.unit).unwrap_or(0) as u32);
    let comment = entry(COMMENT_CHARS, "comment");
    comment.set_text(&draft.comment);
    let remove = gtk::Button::from_icon_name("user-trash-symbolic");
    remove.add_css_class("flat");
    remove.set_valign(gtk::Align::Start);
    remove.set_tooltip_text(Some("Remove this parameter"));
    remove.update_property(&[gtk::accessible::Property::Label("Remove this parameter")]);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for widget in [
      name.upcast_ref::<gtk::Widget>(),
      expression.upcast_ref(),
      value.upcast_ref(),
      unit.upcast_ref(),
      comment.upcast_ref(),
      remove.upcast_ref(),
    ] {
      top.append(widget);
    }
    let problem = problem_label();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.append(&top);
    root.append(&problem);
    let row = RowWidgets {
      root,
      name,
      expression,
      value,
      unit,
      comment,
      problem,
    };
    self.connect_row(&row, &remove, index);
    row
  }

  fn connect_row(self: &Rc<Self>, row: &RowWidgets, remove: &gtk::Button, index: usize) {
    for (entry, set) in [
      (&row.name, set_name as fn(&mut Draft, String)),
      (&row.expression, set_expression),
      (&row.comment, set_comment),
    ] {
      let weak = self.me.clone();
      entry.connect_changed(move |entry| {
        weak
          .upgrade()
          .inspect(|dialog| dialog.edit(index, |draft| set(draft, entry.text().to_string())));
      });
    }
    let weak = self.me.clone();
    row.unit.connect_selected_notify(move |drop_down| {
      let unit = UNITS.get(drop_down.selected() as usize).copied().unwrap_or(Unit::None);
      weak
        .upgrade()
        .inspect(|dialog| dialog.edit(index, |draft| draft.unit = unit));
    });
    let weak = self.me.clone();
    remove.connect_clicked(move |_| {
      weak.upgrade().inspect(|dialog| dialog.remove_row(index));
    });
  }

  fn edit(&self, index: usize, change: impl FnOnce(&mut Draft)) {
    if let Some(draft) = self.drafts.borrow_mut().get_mut(index) {
      change(draft);
    }
    self.recheck();
  }

  /// Adds an empty row (a length) and puts the cursor in its name.
  pub fn add_row(self: &Rc<Self>) {
    self.drafts.borrow_mut().push(Draft::blank());
    self.rebuild_rows();
    if let Some(row) = self.rows.borrow().last() {
      row.name.grab_focus();
    }
  }

  /// Removes row `index`. Expressions that use it show their problem at once; the steps that use it fail at the next
  /// rebuild (the edit can be undone).
  pub fn remove_row(self: &Rc<Self>, index: usize) {
    if index < self.drafts.borrow().len() {
      self.drafts.borrow_mut().remove(index);
      self.rebuild_rows();
    }
  }

  /// Shows what every row comes to and whether Apply is possible.
  fn recheck(&self) {
    let document = self.session.document();
    let drafts = self.drafts.borrow();
    let checks = draft::check(&document, &drafts);
    for (row, check) in self.rows.borrow().iter().zip(&checks) {
      show_check(row, check);
    }
    let lines = draft::warnings(&document, &drafts);
    self.warning.set_text(&lines.join("\n"));
    self.warning.set_visible(!lines.is_empty());
    let clean = checks.iter().all(RowCheck::is_ok);
    self.apply.set_sensitive(clean && draft::is_changed(&document, &drafts));
  }

  // ----- applying -----

  /// Apply: one undo step "Edit parameters"; the dialog closes. A refusal stays in the dialog as a message.
  pub fn press_apply(&self) {
    let drafts = self.drafts.borrow().clone();
    match self
      .session
      .edit("Edit parameters", |document| draft::apply(document, &drafts))
    {
      Ok(()) => {
        self.dismiss();
      }
      Err(error) => {
        let alert = adw::AlertDialog::new(Some("Cannot apply the parameters"), Some(&error.0));
        alert.add_response("ok", "_OK");
        alert.present(Some(&self.dialog));
      }
    }
  }

  // ----- what the smoke run reads and does -----

  /// The rows as they stand in the dialog.
  pub fn drafts(&self) -> Vec<Draft> {
    self.drafts.borrow().clone()
  }

  /// Types into row `index` the way a user does.
  pub fn type_row(&self, index: usize, name: &str, expression: &str) {
    if let Some(row) = self.rows.borrow().get(index) {
      row.name.set_text(name);
      row.expression.set_text(expression);
    }
  }

  /// The warning line about removed parameters that are in use.
  pub fn warning(&self) -> Option<String> {
    self.warning.is_visible().then(|| self.warning.text().to_string())
  }

  /// What row `index` shows: the value text and the problem line.
  pub fn shown(&self, index: usize) -> Option<(String, Option<String>)> {
    let rows = self.rows.borrow();
    let row = rows.get(index)?;
    let problem = row.problem.is_visible().then(|| row.problem.text().to_string());
    Some((row.value.text().to_string(), problem))
  }

  pub fn can_apply(&self) -> bool {
    self.apply.is_sensitive()
  }
}

fn set_name(draft: &mut Draft, text: String) {
  draft.name = text;
}

fn set_expression(draft: &mut Draft, text: String) {
  draft.expression = text;
}

fn set_comment(draft: &mut Draft, text: String) {
  draft.comment = text;
}

fn show_check(row: &RowWidgets, check: &RowCheck) {
  let value = match &check.value {
    Value::Shown(text) => text.as_str(),
    _ => "",
  };
  row.value.set_text(value);
  let (name_bad, value_bad) = (check.name.is_some(), matches!(check.value, Value::Problem(_)));
  toggle(&row.name, "error", name_bad);
  toggle(&row.expression, "error", value_bad);
  row.problem.set_text(check.problem().unwrap_or(""));
  row.problem.set_visible(check.problem().is_some());
  row
    .root
    .update_state(&[gtk::accessible::State::Invalid(if check.is_ok() {
      gtk::AccessibleInvalidState::False
    } else {
      gtk::AccessibleInvalidState::True
    })]);
}

fn toggle(widget: &impl IsA<gtk::Widget>, class: &str, on: bool) {
  if on {
    widget.add_css_class(class);
  } else {
    widget.remove_css_class(class);
  }
}

fn column_titles() -> gtk::Box {
  let titles = gtk::Box::new(gtk::Orientation::Horizontal, 6);
  titles.set_margin_start(12);
  titles.set_margin_end(12);
  titles.set_margin_top(12);
  for (text, chars, expand) in [
    ("Name", NAME_CHARS, false),
    ("Expression", 10, true),
    ("Value", VALUE_CHARS, false),
    ("Unit", 6, false),
    ("Comment", COMMENT_CHARS, false),
  ] {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.add_css_class("caption-heading");
    label.set_xalign(0.0);
    label.set_hexpand(expand);
    label.set_width_chars(chars);
    titles.append(&label);
  }
  let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
  spacer.set_width_request(34);
  titles.append(&spacer);
  titles
}
