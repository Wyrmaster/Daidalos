//! The groups of the owner in the browser (FR-24): the New group button, "Group" and "Move to group" in the context
//! menu, drag and drop of rows, ungrouping and the notes that a refused move gives. The rules are in `drops.rs`, the
//! edits in `session/groups.rs`.

use adw::prelude::*;
use daidalos_model::document::{GroupId, GroupKind};
use gtk::{gdk, gio, glib};

use super::Browser;
use super::actions::show_message;
use super::drops::{self, Target};
use super::picks::kind_of_picks;
use crate::session::groups::{Moved, Place};
use crate::session::{Group, RowKey};

/// The name a new group starts with; the rename field opens right away.
const NEW_NAME: &str = "Group";

/// The most groups the "Move to group" menu lists.
const MENU_GROUPS: usize = 40;

impl Browser {
  /// What the rows stand for when moved, in list order.
  fn moved_of_keys(&self, keys: &[RowKey]) -> Vec<Moved> {
    let document = self.session.document();
    let moved: Vec<Moved> = keys.iter().filter_map(|key| drops::moved_of(&document, key)).collect();
    drops::prune_descendants(&document, &moved)
  }

  /// A refused edit is told to the owner.
  fn note(&self, text: &str) {
    show_message(&self.widget, "Cannot move", text);
  }

  /// The New group button: a group of the kind of the picked rows, holding them; empty when nothing movable is picked.
  pub fn new_group(&self) {
    self.new_group_of(&self.selected_keys(), None);
  }

  /// "New group" of a section header: an empty group of that section's kind.
  pub fn new_group_in(&self, section: Group) {
    let kind = match section {
      Group::Sketches => GroupKind::Sketches,
      _ => GroupKind::Bodies,
    };
    self.make_group(kind, None, &[]);
  }

  /// "Group" in the context menu: the picked rows move into a new group.
  pub fn group_selected(&self) {
    self.new_group();
  }

  fn new_group_of(&self, keys: &[RowKey], parent: Option<GroupId>) {
    let document = self.session.document();
    let kind = kind_of_picks(&document, keys);
    let moved = self.moved_of_keys(keys);
    let parent = parent.or_else(|| drops::common_parent(&document, &moved));
    self.make_group(kind, parent, &moved);
  }

  fn make_group(&self, kind: GroupKind, parent: Option<GroupId>, moved: &[Moved]) {
    let document = self.session.document();
    if moved.iter().any(|thing| thing.kind(&document) != Some(kind)) {
      self.note("A group holds either sketches or bodies, not both.");
      return;
    }
    match self.session.group_things(NEW_NAME, kind, parent, moved) {
      Ok(id) => {
        self.collapsed.borrow_mut().groups.remove(&id);
        self.begin_rename(&RowKey::UserGroup(id));
      }
      Err(error) => self.note(&error.0),
    }
  }

  /// "Move to group": the picked rows go into `group`, or to the top of their section for `None`.
  pub fn move_selection_to(&self, group: Option<GroupId>) {
    let document = self.session.document();
    let moved = self.moved_of_keys(&self.selected_keys());
    let Some(kind) = moved.first().and_then(|thing| thing.kind(&document)) else {
      return;
    };
    let target = group.map_or(Target::Section(kind), Target::Group);
    self.move_things(&moved, target);
  }

  fn move_things(&self, moved: &[Moved], target: Target) {
    let document = self.session.document();
    match drops::plan(&document, moved, target) {
      Ok(Some(place)) => self.apply_place(moved, place),
      Ok(None) => {}
      Err(note) => self.note(&note),
    }
  }

  fn apply_place(&self, moved: &[Moved], place: Place) {
    if let Some(group) = place.to {
      self.collapsed.borrow_mut().groups.remove(&group);
    }
    if let Err(error) = self.session.move_things(moved, place) {
      self.note(&error.0);
    }
  }

  /// "Ungroup": the group goes, its contents move to the group above.
  pub fn ungroup(&self, key: &RowKey) {
    if let Err(error) = self.session.delete(key) {
      show_message(&self.widget, "Cannot ungroup", &error.0);
    }
  }

  /// The text a drag that starts on `key` carries: the picked rows when `key` is one of them, else `key` alone.
  pub fn drag_payload(&self, key: &RowKey) -> Option<String> {
    let picked = self.selected_keys();
    let keys = if picked.contains(key) {
      picked
    } else {
      vec![key.clone()]
    };
    let moved = self.moved_of_keys(&keys);
    let own = self.moved_of_keys(std::slice::from_ref(key));
    (!moved.is_empty() && !own.is_empty()).then(|| drops::encode(&moved))
  }

  /// Something was dropped on the row `key`; returns whether it was taken.
  pub fn dropped(&self, key: &RowKey, text: &str) -> bool {
    self.hint_drop(key, false);
    let moved = drops::decode(text);
    let document = self.session.document();
    let Some(target) = drops::target_of(&document, key) else {
      return false;
    };
    if moved.is_empty() {
      return false;
    }
    self.move_things(&moved, target);
    true
  }

  /// Whether a drop on `key` could be taken at all (rows that take no drop show no hint).
  pub fn takes_drops(&self, key: &RowKey) -> bool {
    drops::target_of(&self.session.document(), key).is_some()
  }

  /// The groups the "Move to group" menu lists for items of `kind`, with their path as the label.
  pub(super) fn move_menu(&self, kind: GroupKind) -> gio::Menu {
    let document = self.session.document();
    let menu = gio::Menu::new();
    menu.append_item(&move_item("Top level", -1));
    let of_kind = || document.groups().iter().filter(|group| group.kind == kind);
    for group in of_kind().take(MENU_GROUPS) {
      let mut path = vec![group.name.clone()];
      let mut up = group.parent;
      while let Some(parent) = up.and_then(|id| document.group(id)).filter(|_| path.len() < 8) {
        path.insert(0, parent.name.clone());
        up = parent.parent;
      }
      menu.append_item(&move_item(&path.join(" / "), group.id.0 as i64));
    }
    if of_kind().count() > MENU_GROUPS {
      menu.append(Some("More groups: drag the rows onto them"), None);
    }
    menu
  }

  /// The kind of the first picked row that can be moved.
  pub(super) fn picked_kind(&self) -> Option<GroupKind> {
    let document = self.session.document();
    self
      .moved_of_keys(&self.selected_keys())
      .first()
      .and_then(|thing| thing.kind(&document))
  }

  /// Shows a drop hint on a row while a drag is over it.
  pub fn hint_drop(&self, key: &RowKey, on: bool) {
    let widget = self
      .widgets
      .borrow()
      .values()
      .find(|widget| widget.key().as_ref() == Some(key))
      .cloned();
    if let Some(widget) = widget {
      if on {
        widget.root.add_css_class("daidalos-drop");
      } else {
        widget.root.remove_css_class("daidalos-drop");
      }
    }
  }
}

fn move_item(label: &str, group: i64) -> gio::MenuItem {
  let item = gio::MenuItem::new(Some(label), None);
  item.set_action_and_target_value(Some("browser.move-to"), Some(&group.to_variant()));
  item
}

/// The text a drop carries, when it is text.
pub fn drop_value(value: &glib::Value) -> Option<String> {
  value.get::<String>().ok()
}

/// The drag action of rows.
pub const DRAG_ACTIONS: gdk::DragAction = gdk::DragAction::MOVE;
