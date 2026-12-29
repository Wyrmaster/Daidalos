//! What the chips do: the actions of the context menu (group `timeline`), editing on a double click, reordering by
//! drop, renaming in a dialog. Everything goes through the session, so one undo step each.

use std::rc::Rc;

use adw::prelude::*;
use daidalos_model::document::StepId;
use gtk::gio;

use super::Timeline;
use super::items::{self, MenuAction};
use crate::browser::actions::confirm_delete;
use crate::session::RowKey;

const GROUP: &str = "timeline";
const ALL: [MenuAction; 9] = [
  MenuAction::Edit,
  MenuAction::Rename,
  MenuAction::Suppress,
  MenuAction::Unsuppress,
  MenuAction::RollbackHere,
  MenuAction::RollForward,
  MenuAction::MoveEarlier,
  MenuAction::MoveLater,
  MenuAction::Delete,
];

/// Installs the `timeline.*` actions of the context menu.
pub fn install(timeline: &Rc<Timeline>) {
  let group = gio::SimpleActionGroup::new();
  for action in ALL {
    let simple = gio::SimpleAction::new(action.name(), None);
    let weak = timeline.weak();
    simple.connect_activate(move |_, _| {
      let Some(timeline) = weak.upgrade() else {
        return;
      };
      if let Some(id) = timeline.target.get() {
        timeline.run(action, id);
      }
    });
    group.add_action(&simple);
  }
  timeline.widget.insert_action_group(GROUP, Some(&group));
}

impl Timeline {
  /// Double click or Enter on a step: its dialog, or the rename dialog for a step that has none.
  pub fn activate(&self, id: StepId) {
    if self.is_editable(id) {
      let _ = self.widget.activate_action("win.edit-step", Some(&id.0.to_variant()));
    } else {
      self.run(MenuAction::Rename, id);
    }
  }

  /// Does `action` for the step `id`; a refusal is said in a toast.
  pub fn run(&self, action: MenuAction, id: StepId) {
    if let Err(message) = self.perform(action, id) {
      self.tell(&message);
    }
  }

  fn perform(&self, action: MenuAction, id: StepId) -> Result<(), String> {
    match action {
      MenuAction::Edit | MenuAction::Rename | MenuAction::Delete => {
        self.open_dialog(action, id);
        Ok(())
      }
      MenuAction::Suppress | MenuAction::Unsuppress => self
        .session
        .set_suppressed(&RowKey::Step(id), action == MenuAction::Suppress)
        .map_err(|error| error.0),
      MenuAction::RollbackHere | MenuAction::RollForward => {
        let marker = (action == MenuAction::RollbackHere).then_some(id);
        self.session.set_rollback(marker).map_err(|error| error.0)
      }
      MenuAction::MoveEarlier => self.step_by(id, -1),
      MenuAction::MoveLater => self.step_by(id, 1),
    }
  }

  /// The actions that open a dialog: the step's own, the name, the question before a delete.
  fn open_dialog(&self, action: MenuAction, id: StepId) {
    match action {
      MenuAction::Edit => self.activate(id),
      MenuAction::Rename => self.ask_name(id),
      _ => confirm_delete(&self.session, &self.widget, &RowKey::Step(id)),
    }
  }

  fn step_by(&self, id: StepId, delta: isize) -> Result<(), String> {
    let index = self.index_of(id).ok_or("The step is gone.")?;
    let to = index
      .checked_add_signed(delta)
      .filter(|to| *to < self.shown.borrow().len())
      .ok_or("The step is already at the end.")?;
    self.session.move_step(id, to).map_err(|error| error.0)
  }

  /// Why the step `dragged` cannot be dropped onto the step `onto`, or `None` when it can.
  pub fn drop_problem(&self, dragged: StepId, onto: StepId) -> Option<String> {
    let to = self.index_of(onto)?;
    self.session.check_move(dragged, to).err()
  }

  /// Drops the step `dragged` onto the step `onto`: it takes that place. A refusal is said in a toast.
  pub fn drop_step(&self, dragged: StepId, onto: StepId) -> Result<(), String> {
    let result = match self.index_of(onto) {
      Some(to) => self.session.move_step(dragged, to).map_err(|error| error.0),
      None => Err("The step is gone.".to_string()),
    };
    if let Err(message) = &result {
      self.tell(message);
    }
    result
  }

  /// The actions of the context menu of `id`, in menu order.
  pub fn menu_of(&self, id: StepId) -> Vec<MenuAction> {
    self.sections_of(id).into_iter().flatten().collect()
  }

  fn sections_of(&self, id: StepId) -> Vec<Vec<MenuAction>> {
    let Some(index) = self.index_of(id) else {
      return Vec::new();
    };
    let gap = items::marker_gap(&self.session.document());
    items::menu_sections(&self.shown.borrow(), index, self.is_editable(id), gap)
  }

  /// Opens the context menu of `id` at the pointer (`at`), or under the chip.
  pub fn open_menu(&self, id: StepId, at: Option<(f64, f64)>) {
    let Some(chip) = self.chip(id) else {
      return;
    };
    self.target.set(Some(id));
    let menu = gio::Menu::new();
    for section in self.sections_of(id) {
      let part = gio::Menu::new();
      for action in section {
        part.append(Some(action.label()), Some(&format!("{GROUP}.{}", action.name())));
      }
      menu.append_section(None, &part);
    }
    self.popover.set_menu_model(Some(&menu));
    let (x, y) = at.unwrap_or((0.0, f64::from(chip.height())));
    let point = chip
      .compute_point(&self.widget, &gtk::graphene::Point::new(x as f32, y as f32))
      .map_or((0, 0), |point| (point.x() as i32, point.y() as i32));
    self
      .popover
      .set_pointing_to(Some(&gtk::gdk::Rectangle::new(point.0, point.1, 1, 1)));
    self.popover.popup();
  }

  /// The rename dialog: a field with the name, checked as it is typed.
  fn ask_name(&self, id: StepId) {
    let key = RowKey::Step(id);
    let Some(current) = self.session.name_of(&key) else {
      return;
    };
    let entry = gtk::Entry::new();
    entry.set_text(&current);
    entry.set_activates_default(true);
    let dialog = adw::AlertDialog::new(Some("Rename Step"), None);
    dialog.set_extra_child(Some(&entry));
    dialog.add_responses(&[("cancel", "_Cancel"), ("rename", "_Rename")]);
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");
    let session = Rc::clone(&self.session);
    entry.connect_changed({
      let (dialog, session, key) = (dialog.clone(), Rc::clone(&session), key.clone());
      move |entry| {
        let problem = session.check_rename(&key, &entry.text()).err();
        dialog.set_body(problem.as_deref().unwrap_or(""));
        dialog.set_response_enabled("rename", problem.is_none());
      }
    });
    let weak = self.weak();
    dialog.connect_response(None, {
      let entry = entry.clone();
      move |_, response| {
        let (Some(timeline), "rename") = (weak.upgrade(), response) else {
          return;
        };
        if let Err(error) = timeline.session.rename(&key, &entry.text()) {
          timeline.tell(&error.0);
        }
      }
    });
    dialog.present(Some(&self.widget));
    entry.grab_focus();
  }
}
