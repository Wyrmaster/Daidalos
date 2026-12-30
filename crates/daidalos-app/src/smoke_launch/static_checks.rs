//! What can be read from the launched window without driving it: every menu item, header button and shortcut names an
//! action that exists, accelerators parse and do not collide, and the shortcuts window lists real actions.

use std::collections::{BTreeMap, BTreeSet};

use adw::prelude::*;
use gtk::gio;

use super::audit::Audit;
use super::widgets::all_of;

/// Every action name used by the items of `menu` (sections and submenus included).
fn menu_actions(menu: &gio::MenuModel, found: &mut BTreeSet<String>) {
  for index in 0..menu.n_items() {
    if let Some(action) = menu
      .item_attribute_value(index, "action", None)
      .and_then(|value| value.str().map(str::to_string))
    {
      found.insert(action);
    }
    for link in ["section", "submenu"] {
      if let Some(child) = menu.item_link(index, link) {
        menu_actions(&child, found);
      }
    }
  }
}

/// The actions named by every menu button and action button of the window (`win.new` and so on).
fn named_in_widgets(audit: &Audit) -> BTreeSet<String> {
  let mut found = BTreeSet::new();
  for button in all_of::<gtk::MenuButton>(&audit.window) {
    if let Some(menu) = button.menu_model() {
      menu_actions(&menu, &mut found);
    }
  }
  for widget in super::widgets::descendants(audit.window.upcast_ref()) {
    if let Some(name) = widget
      .dynamic_cast_ref::<gtk::Actionable>()
      .and_then(|a| a.action_name())
    {
      found.insert(name.to_string());
    }
  }
  found
}

/// The name without the target (`win.shading::flat` -> `win.shading`).
fn base(name: &str) -> &str {
  name.split("::").next().unwrap_or(name)
}

fn exists(audit: &Audit, full: &str) -> bool {
  match base(full).split_once('.') {
    Some(("win", name)) => audit.window.lookup_action(name).is_some(),
    Some(("app", name)) => audit.app.lookup_action(name).is_some(),
    _ => false,
  }
}

fn check_menu_items(audit: &Audit) {
  let named = named_in_widgets(audit);
  let missing: Vec<&String> = named
    .iter()
    .filter(|name| (name.starts_with("win.") || name.starts_with("app.")) && !exists(audit, name))
    .collect();
  audit.ran(
    "menus",
    &format!(
      "every action named by a header button or menu item exists ({} names; missing: {missing:?})",
      named.len()
    ),
    missing.is_empty() && !named.is_empty(),
  );
  let disabled: Vec<&String> = named
    .iter()
    .filter(|name| name.starts_with("app.") && !audit.app.lookup_action(&name[4..]).is_some_and(|a| a.is_enabled()))
    .collect();
  audit.ran(
    "menus",
    &format!("no menu item is a disabled placeholder (disabled: {disabled:?})"),
    disabled.is_empty(),
  );
}

fn all_accelerators(audit: &Audit) -> BTreeMap<String, Vec<String>> {
  let mut accels = BTreeMap::new();
  for detailed in audit.app.list_action_descriptions() {
    let keys: Vec<String> = audit
      .app
      .accels_for_action(&detailed)
      .iter()
      .map(|key| key.to_string())
      .collect();
    if !keys.is_empty() {
      accels.insert(detailed.to_string(), keys);
    }
  }
  accels
}

fn check_accelerators(audit: &Audit) {
  let accels = all_accelerators(audit);
  let broken: Vec<&String> = accels
    .iter()
    .filter(|(name, keys)| !exists(audit, name) || keys.iter().any(|key| gtk::accelerator_parse(key).is_none()))
    .map(|(name, _)| name)
    .collect();
  audit.ran(
    "accelerators",
    &format!(
      "every accelerator parses and belongs to an existing action ({} actions; broken: {broken:?})",
      accels.len()
    ),
    broken.is_empty() && accels.len() > 30,
  );
  let mut owners: BTreeMap<&str, &str> = BTreeMap::new();
  let mut clashes = Vec::new();
  for (name, keys) in &accels {
    for key in keys {
      if let Some(other) = owners.insert(key, name) {
        clashes.push(format!("{key}: {other} and {name}"));
      }
    }
  }
  audit.ran(
    "accelerators",
    &format!("no key is bound to two actions (clashes: {clashes:?})"),
    clashes.is_empty(),
  );
}

/// The table of the editable shortcuts (FR-23) against the launched window: every window-wide shortcut names an action that
/// exists and has exactly its keys registered, and every key of the table (the keys of the 3D view, the sketch letters
/// and the browser's keys too) parses.
fn check_keymap(audit: &Audit) {
  use crate::keymap::chord::Chord;
  use crate::keymap::table::Scope;
  let (globals, missing, wrong, unparsable) = crate::keymap::live::with(|keymap| {
    let globals: Vec<&str> = keymap
      .entries()
      .iter()
      .filter(|entry| entry.scope == Scope::Global)
      .map(|entry| entry.id.as_str())
      .collect();
    let missing: Vec<&str> = globals.iter().copied().filter(|id| !exists(audit, id)).collect();
    let wrong: Vec<&str> = globals
      .iter()
      .copied()
      .filter(|id| {
        // GTK spells `<Primary>` as `<Control>`, so the keys are compared as combinations, not as text.
        let mut registered: Vec<Chord> = audit
          .app
          .accels_for_action(id)
          .iter()
          .filter_map(|text| Chord::parse(text).ok())
          .collect();
        let mut wanted = keymap.keys(id);
        registered.sort();
        wanted.sort();
        registered != wanted
      })
      .collect();
    let unparsable: Vec<String> = keymap
      .entries()
      .iter()
      .flat_map(|entry| keymap.accelerators(&entry.id))
      .filter(|key| gtk::ShortcutTrigger::parse_string(key).is_none())
      .collect();
    (globals.len(), missing.len(), wrong.len(), unparsable)
  });
  audit.ran(
    "accelerators",
    &format!(
      "every window-wide shortcut of the table is an existing action with its keys registered ({globals} shortcuts; \
      missing: {missing}; registered differently: {wrong})"
    ),
    globals > 40 && missing == 0 && wrong == 0,
  );
  audit.ran(
    "accelerators",
    &format!("every key of the table parses (unparsable: {unparsable:?})"),
    unparsable.is_empty(),
  );
}

/// The `win.`/`app.` action names the shortcuts window lists, and the literal keys it shows.
fn shortcut_actions(window: &gtk::ShortcutsWindow) -> Vec<String> {
  all_of::<gtk::ShortcutsShortcut>(window)
    .iter()
    .filter_map(|shortcut| shortcut.action_name())
    .map(|name| name.to_string())
    .collect()
}

fn check_shortcuts_window(audit: &Audit) {
  let window = crate::shortcuts::build();
  let names = shortcut_actions(&window);
  let missing: Vec<&String> = names.iter().filter(|name| !exists(audit, name)).collect();
  audit.ran(
    "app.shortcuts",
    &format!(
      "every action the shortcuts window lists exists ({} actions; missing: {missing:?})",
      names.len()
    ),
    missing.is_empty() && names.len() > 40,
  );
  let accels = all_accelerators(audit);
  // An action the owner or the table left without a key has a hidden row.
  let unbound: Vec<&String> = names
    .iter()
    .filter(|name| !accels.contains_key(name.as_str()))
    .filter(|name| !crate::keymap::live::with(|keymap| keymap.keys(name).is_empty()))
    .collect();
  audit.ran(
    "app.shortcuts",
    &format!("every listed action has an accelerator to show (without: {unbound:?})"),
    unbound.is_empty(),
  );
  window.destroy();
}

/// The window actions that exist and are named neither by a menu, a header button nor the shortcuts window.
fn check_unreachable(audit: &Audit) {
  let mut named = named_in_widgets(audit);
  let shortcuts = crate::shortcuts::build();
  named.extend(shortcut_actions(&shortcuts));
  shortcuts.destroy();
  let hidden: Vec<String> = audit
    .window_actions()
    .into_iter()
    .filter(|name| !named.iter().any(|used| base(used) == name))
    // Reached by the browser and timeline menus, the Create/Edit menu's items or the viewport keys instead.
    .filter(|name| !name.starts_with("win.tool-") && !name.starts_with("win.view-"))
    // Reached by the Edit items of the browser and timeline menus, and by the entries of the recent list (empty in a
    // run that is not a real launch).
    .filter(|name| !["win.edit-step", "win.open-recent"].contains(&name.as_str()))
    .collect();
  audit.ran(
    "menus",
    &format!("every window action is reachable from a menu, a button or the shortcuts window (not: {hidden:?})"),
    hidden.is_empty(),
  );
}

pub fn run(audit: &Audit) {
  check_menu_items(audit);
  check_accelerators(audit);
  check_keymap(audit);
  check_shortcuts_window(audit);
  check_unreachable(audit);
}
