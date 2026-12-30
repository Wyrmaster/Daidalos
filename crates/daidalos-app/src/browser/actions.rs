//! The context menu of a row, its actions, the keys of the list (F2, Delete) and the delete confirmation.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::Browser;
use crate::session::{DeletePlan, Group, RowKey, Session};

/// The action group name; the actions are `browser.rename` and so on.
const GROUP: &str = "browser";

fn simple(
  group: &gio::SimpleActionGroup,
  name: &str,
  run: impl Fn(&Browser, &RowKey) + 'static,
  browser: &Rc<Browser>,
) {
  let action = gio::SimpleAction::new(name, None);
  let weak = Rc::downgrade(browser);
  action.connect_activate(move |_, _| {
    let Some(browser) = weak.upgrade() else {
      return;
    };
    let key = browser.target.borrow().clone();
    if let Some(key) = key {
      run(&browser, &key);
    }
  });
  group.add_action(&action);
}

/// Installs the `browser.*` actions of the context menu.
pub fn install(browser: &Rc<Browser>) {
  let group = gio::SimpleActionGroup::new();
  simple(&group, "rename", |browser, key| browser.begin_rename(key), browser);
  simple(&group, "suppress", |browser, key| browser.suppress(key, true), browser);
  simple(
    &group,
    "unsuppress",
    |browser, key| browser.suppress(key, false),
    browser,
  );
  simple(&group, "delete", |browser, key| browser.request_delete(key), browser);
  simple(
    &group,
    "show-only",
    |browser, key| browser.session.show_only(key),
    browser,
  );
  simple(&group, "show-all", |browser, _| browser.session.show_all(), browser);
  install_group_actions(&group, browser);
  browser.widget.insert_action_group(GROUP, Some(&group));
}

/// The actions of FR-24: Group, Ungroup, New group in a section and Move to group (the target is the group id, -1 for the
/// top of the section).
fn install_group_actions(group: &gio::SimpleActionGroup, browser: &Rc<Browser>) {
  simple(group, "group", |browser, _| browser.group_selected(), browser);
  simple(group, "ungroup", |browser, key| browser.ungroup(key), browser);
  simple(
    group,
    "new-group-here",
    |browser, key| {
      if let RowKey::Group(section) = key {
        browser.new_group_in(*section);
      }
    },
    browser,
  );
  let action = gio::SimpleAction::new("move-to", Some(glib::VariantTy::INT64));
  let weak = Rc::downgrade(browser);
  action.connect_activate(move |_, target| {
    let (Some(browser), Some(id)) = (weak.upgrade(), target.and_then(|target| target.get::<i64>())) else {
      return;
    };
    browser.move_selection_to((id >= 0).then_some(daidalos_model::document::GroupId(id as u64)));
  });
  group.add_action(&action);
}

/// F2 renames, Delete asks to delete, while the list has the focus.
pub fn install_keys(browser: &Rc<Browser>) {
  let controller = gtk::ShortcutController::new();
  controller.set_scope(gtk::ShortcutScope::Local);
  let weak = Rc::downgrade(browser);
  let rename = gtk::CallbackAction::new(move |_, _| {
    weak.upgrade().inspect(|browser| browser.rename_selected());
    glib::Propagation::Stop
  });
  controller.add_shortcut(gtk::Shortcut::new(
    gtk::ShortcutTrigger::parse_string("F2"),
    Some(rename),
  ));
  let weak = Rc::downgrade(browser);
  let group = gtk::CallbackAction::new(move |_, _| {
    weak.upgrade().inspect(|browser| browser.group_selected());
    glib::Propagation::Stop
  });
  controller.add_shortcut(gtk::Shortcut::new(
    gtk::ShortcutTrigger::parse_string("<Control>g"),
    Some(group),
  ));
  for trigger in ["Menu", "<Shift>F10"] {
    let weak = Rc::downgrade(browser);
    let menu = gtk::CallbackAction::new(move |_, _| {
      weak.upgrade().inspect(|browser| browser.menu_of_selected());
      glib::Propagation::Stop
    });
    controller.add_shortcut(gtk::Shortcut::new(
      gtk::ShortcutTrigger::parse_string(trigger),
      Some(menu),
    ));
  }
  let weak = Rc::downgrade(browser);
  let delete = gtk::CallbackAction::new(move |_, _| {
    weak.upgrade().inspect(|browser| browser.delete_selected());
    glib::Propagation::Stop
  });
  controller.add_shortcut(gtk::Shortcut::new(
    gtk::ShortcutTrigger::parse_string("Delete"),
    Some(delete),
  ));
  browser.list.add_controller(controller);
}

fn menu_item(menu: &gio::Menu, label: &str, action: &str) {
  menu.append(Some(label), Some(&format!("{GROUP}.{action}")));
}

impl Browser {
  fn menu_for(&self, key: &RowKey) -> gio::Menu {
    let menu = gio::Menu::new();
    let edit = gio::Menu::new();
    menu_item(&edit, "_Rename", "rename");
    menu.append_section(None, &edit);
    self.append_edit_feature(&menu, key);
    self.append_group_entries(&menu, key);
    self.append_combine(&menu);
    if key.has_eye() && !matches!(key, RowKey::UserGroup(_)) {
      let show = gio::Menu::new();
      menu_item(&show, "Show _Only", "show-only");
      menu_item(&show, "Show _All", "show-all");
      menu.append_section(None, &show);
    }
    if self.session.suppress_target(key).is_some() {
      let suppress = gio::Menu::new();
      if self.session.is_suppressed(key) {
        menu_item(&suppress, "_Unsuppress", "unsuppress");
      } else {
        menu_item(&suppress, "_Suppress", "suppress");
      }
      menu.append_section(None, &suppress);
    }
    let delete = gio::Menu::new();
    menu_item(&delete, "_Delete\u{2026}", "delete");
    menu.append_section(None, &delete);
    menu
  }

  /// Join, Cut and Intersect (FR-21) when two or more bodies are selected.
  fn append_combine(&self, menu: &gio::Menu) {
    let bodies: Vec<_> = self
      .selected_keys()
      .iter()
      .filter_map(|key| match key {
        RowKey::Body(id) => Some(*id),
        _ => None,
      })
      .collect();
    if crate::tools::context_menu::combine_offered(&self.session.snapshot(), &bodies) {
      menu.append_section(None, &crate::tools::context_menu::combine_section());
    }
  }

  /// "Group" and "Move to group" for rows that can be moved, "Ungroup" for a group (FR-24).
  fn append_group_entries(&self, menu: &gio::Menu, key: &RowKey) {
    let section = gio::Menu::new();
    if self.picked_kind().is_some() {
      menu_item(&section, "_Group", "group");
    }
    if let Some(kind) = self.picked_kind() {
      section.append_submenu(Some("_Move to Group"), &self.move_menu(kind));
    }
    if matches!(key, RowKey::UserGroup(_)) {
      menu_item(&section, "_Ungroup", "ungroup");
    }
    menu.append_section(None, &section);
  }

  /// "Edit Feature" for a row whose step has a dialog (the body of an extrusion, for now).
  fn append_edit_feature(&self, menu: &gio::Menu, key: &RowKey) {
    let Some(step) = self.session.suppress_target(key) else {
      return;
    };
    if !self.editable.borrow().as_ref().is_some_and(|editable| editable(step)) {
      return;
    }
    let section = gio::Menu::new();
    let is_sketch = self
      .session
      .document()
      .step(step)
      .is_some_and(|found| matches!(found.kind, daidalos_model::document::StepKind::Sketch(_)));
    let label = if is_sketch {
      "_Edit Sketch"
    } else {
      "_Edit Feature\u{2026}"
    };
    let item = gio::MenuItem::new(Some(label), None);
    item.set_action_and_target_value(Some("win.edit-step"), Some(&step.0.to_variant()));
    section.append_item(&item);
    menu.append_section(None, &section);
  }

  /// The Menu key and Shift+F10: the context menu of the first selected row, at its row.
  pub fn menu_of_selected(&self) {
    let Some(key) = self.selected_keys().first().cloned() else {
      return;
    };
    let row = self
      .widgets
      .borrow()
      .values()
      .find(|widget| widget.key().as_ref() == Some(&key))
      .map(|widget| widget.root.clone());
    match row {
      Some(row) => self.show_menu(&key, &row, 12.0, 12.0),
      None => self.show_menu(&key, &self.widget, 12.0, 12.0),
    }
  }

  /// The menu of the Bodies and Sketches headers.
  fn section_menu(&self) -> gio::Menu {
    let menu = gio::Menu::new();
    let section = gio::Menu::new();
    menu_item(&section, "_New Group", "new-group-here");
    menu.append_section(None, &section);
    menu
  }

  /// Opens the context menu of `key` at (`x`, `y`) in `row`.
  pub fn show_menu(&self, key: &RowKey, row: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    if matches!(key, RowKey::Group(Group::Construction | Group::Parameters)) {
      return;
    }
    *self.target.borrow_mut() = Some(key.clone());
    if !self.selected_keys().contains(key) && !matches!(key, RowKey::Group(_)) {
      self.pick_row(key);
    }
    let menu = match key {
      RowKey::Group(_) => self.section_menu(),
      _ => self.menu_for(key),
    };
    self.popover.set_menu_model(Some(&menu));
    let at = row
      .compute_point(&self.widget, &gtk::graphene::Point::new(x as f32, y as f32))
      .map_or((0, 0), |point| (point.x() as i32, point.y() as i32));
    self
      .popover
      .set_pointing_to(Some(&gtk::gdk::Rectangle::new(at.0, at.1, 1, 1)));
    self.popover.popup();
  }

  pub fn suppress(&self, key: &RowKey, suppressed: bool) {
    if let Err(error) = self.session.set_suppressed(key, suppressed) {
      self.message("Cannot change the step", &error.0);
    }
  }

  /// Delete: asks for the first selected row.
  pub fn delete_selected(&self) {
    if let Some(key) = self.selected_keys().first() {
      self.request_delete(key);
    }
  }

  /// Asks before deleting; the dialog names the steps that depend on it.
  pub fn request_delete(&self, key: &RowKey) {
    confirm_delete(&self.session, &self.widget, key);
  }

  fn message(&self, title: &str, body: &str) {
    show_message(&self.widget, title, body);
  }
}

/// A message with an OK button over `parent`.
pub fn show_message(parent: &impl IsA<gtk::Widget>, title: &str, body: &str) {
  let dialog = adw::AlertDialog::new(Some(title), Some(body));
  dialog.add_response("ok", "_OK");
  dialog.present(Some(parent));
}

/// Asks whether to delete `key` (naming the steps that depend on it) and deletes it on a yes. Used by the browser and the
/// timeline.
pub fn confirm_delete(session: &Rc<Session>, parent: &impl IsA<gtk::Widget>, key: &RowKey) {
  let Some(plan) = session.delete_plan(key) else {
    return;
  };
  let (title, button) = delete_words(key, &plan);
  let dialog = adw::AlertDialog::new(Some(&title), Some(&delete_text(&plan)));
  dialog.add_responses(&[("cancel", "_Cancel"), ("delete", button)]);
  dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
  dialog.set_default_response(Some("cancel"));
  dialog.set_close_response("cancel");
  let (session, key, parent_ref) = (
    Rc::clone(session),
    key.clone(),
    parent.upcast_ref::<gtk::Widget>().downgrade(),
  );
  dialog.connect_response(None, move |_, response| {
    if response != "delete" {
      return;
    }
    if let (Err(error), Some(parent)) = (session.delete(&key), parent_ref.upgrade()) {
      show_message(&parent, "Cannot delete", &error.0);
    }
  });
  dialog.present(Some(parent));
}

/// The title and the button of the delete dialog: a group is ungrouped, its contents stay.
pub fn delete_words(key: &RowKey, plan: &DeletePlan) -> (String, &'static str) {
  match (key, plan.what.strip_prefix("Group ")) {
    (RowKey::UserGroup(_), Some(name)) => (format!("Ungroup {name}?"), "_Ungroup"),
    _ => (format!("Delete {}?", plan.what), "_Delete"),
  }
}

/// What the delete dialog says below the title.
pub fn delete_text(plan: &DeletePlan) -> String {
  let mut lines: Vec<String> = plan.notes.clone();
  if !plan.dependents.is_empty() {
    lines.push(format!(
      "{} depend on it and will be flagged: {}.",
      plan.dependents.len(),
      plan.dependents.join(", ")
    ));
  }
  lines.push("You can undo this.".to_string());
  lines.join("\n")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn deleting_a_group_is_called_ungrouping() {
    let plan = DeletePlan {
      what: "Group 'Frame'".into(),
      dependents: Vec::new(),
      notes: Vec::new(),
    };
    let key = RowKey::UserGroup(daidalos_model::document::GroupId(1));
    assert_eq!(delete_words(&key, &plan), ("Ungroup 'Frame'?".to_string(), "_Ungroup"));
    let step = RowKey::Step(daidalos_model::document::StepId(1));
    assert_eq!(delete_words(&step, &plan).1, "_Delete");
  }

  #[test]
  fn the_delete_text_names_the_dependents_and_offers_undo() {
    let plan = DeletePlan {
      what: "Step 'Base'".into(),
      dependents: vec!["Holes".into(), "Pocket".into()],
      notes: vec!["The body 'Bracket' made by it goes with it.".into()],
    };
    let text = delete_text(&plan);
    assert!(text.contains("goes with it"));
    assert!(text.contains("2 depend on it and will be flagged: Holes, Pocket."));
    assert!(text.ends_with("You can undo this."));
    let lonely = DeletePlan {
      what: "Parameter 'a'".into(),
      dependents: Vec::new(),
      notes: Vec::new(),
    };
    assert_eq!(delete_text(&lonely), "You can undo this.");
  }
}
