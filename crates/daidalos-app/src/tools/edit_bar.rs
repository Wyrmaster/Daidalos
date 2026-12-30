//! The Create/Edit bar along the top of the work area (FR-20; pure): one button per tool of the Create/Edit menu, with
//! Combine as Join, Cut and Intersect. This module says which buttons there are and how they look (label, tooltip with
//! the shortcut, disabled with the reason); `ui.rs` builds the widgets and rebuilds them only when the buttons changed.

use super::registry::ToolRegistry;
use crate::session::Snapshot;

/// One button of the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct EditButton {
  pub id: &'static str,
  pub label: &'static str,
  pub icon: &'static str,
  /// The heading of the group the tool is in: a separator is drawn where it changes.
  pub section: &'static str,
  /// Label, shortcut in brackets, and when the button is disabled the reason.
  pub tip: String,
  pub enabled: bool,
}

/// The tooltip of a button: "Fillet (Ctrl+Shift+F)", and for a disabled one "Fillet: Needs a solid body".
pub fn tooltip(label: &str, shortcut: Option<&str>, needs: &str, enabled: bool) -> String {
  let mut tip = label.to_string();
  if let Some(shortcut) = shortcut.filter(|text| !text.is_empty()) {
    tip = format!("{tip} ({shortcut})");
  }
  if !enabled && !needs.is_empty() {
    tip = format!("{tip}: {needs}");
  }
  tip
}

/// The buttons for the document `snapshot`; `shortcut` gives the label of a tool's key ("Ctrl+Shift+X").
pub fn buttons(
  registry: &ToolRegistry,
  snapshot: &Snapshot,
  shortcut: &dyn Fn(&str) -> Option<String>,
) -> Vec<EditButton> {
  registry
    .bar_defs()
    .map(|def| {
      let enabled = (def.enabled)(snapshot);
      EditButton {
        id: def.id,
        label: def.label,
        icon: def.icon,
        section: def.section,
        tip: tooltip(def.label, shortcut(def.id).as_deref(), def.needs, enabled),
        enabled,
      }
    })
    .collect()
}

/// "Shift+Ctrl+X" (GTK's order) as "Ctrl+Shift+X", the order of the manual: Ctrl, Shift, Alt, Super, then the key.
pub fn normalise_shortcut(label: &str) -> String {
  let rank = |part: &str| match part {
    "Ctrl" => 0,
    "Shift" => 1,
    "Alt" => 2,
    "Super" => 3,
    _ => 4,
  };
  let mut parts: Vec<&str> = label.split('+').collect();
  parts.sort_by_key(|part| rank(part));
  parts.join("+")
}

/// What the bar shows: nothing known yet, hidden, or these buttons.
#[derive(Debug, Default)]
pub struct EditBarState {
  shown: Option<Option<Vec<EditButton>>>,
  /// The document (by identity) the buttons were worked out for.
  document: Option<usize>,
}

impl EditBarState {
  /// Whether the widgets must change to show `wanted` (`None`: the bar is hidden).
  pub fn needs_update(&self, wanted: &Option<Vec<EditButton>>) -> bool {
    self.shown.as_ref() != Some(wanted)
  }

  /// Whether the buttons have to be worked out again: `document` is the document of a visible bar (`None`: hidden).
  pub fn needs_work(&self, document: Option<usize>) -> bool {
    self.shown.is_none() || self.document != document
  }

  pub fn set(&mut self, shown: Option<Vec<EditButton>>, document: Option<usize>) {
    self.shown = Some(shown);
    self.document = document;
  }

  /// The buttons on screen, when the bar is shown.
  pub fn buttons(&self) -> Option<&[EditButton]> {
    self.shown.as_ref().and_then(Option::as_deref)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::tools::builtin;
  use crate::viewport::demo::build_demo;

  fn snapshot(document: &str) -> Snapshot {
    let model = build_demo(document).unwrap();
    Snapshot {
      document: model.document().clone(),
      model: None,
      view: Default::default(),
    }
  }

  fn empty() -> Snapshot {
    Snapshot {
      document: std::sync::Arc::new(daidalos_model::document::Document::new()),
      model: None,
      view: Default::default(),
    }
  }

  fn keys(id: &str) -> Option<String> {
    builtin::registry()
      .get(id)
      .and_then(|def| def.accel)
      .map(str::to_string)
  }

  #[test]
  fn the_bar_has_every_tool_of_the_menu_and_combine_as_three_buttons() {
    let registry = builtin::registry();
    let shown = buttons(&registry, &empty(), &keys);
    let ids: Vec<&str> = shown.iter().map(|button| button.id).collect();
    for def in registry.menu_defs().filter(|def| def.id != builtin::COMBINE) {
      assert!(ids.contains(&def.id), "{} is missing", def.id);
    }
    assert!(!ids.contains(&builtin::COMBINE));
    let labels: Vec<&str> = shown
      .iter()
      .filter(|button| button.id.starts_with("combine-"))
      .map(|button| button.label)
      .collect();
    assert_eq!(labels, ["Join", "Cut", "Intersect"]);
    assert_eq!(ids.len(), registry.menu_defs().count() + 2);
  }

  #[test]
  fn a_disabled_button_says_what_it_needs_and_an_enabled_one_does_not() {
    let registry = builtin::registry();
    let bare = buttons(&registry, &empty(), &|_| None);
    let fillet = bare.iter().find(|button| button.id == builtin::FILLET).unwrap();
    assert!(!fillet.enabled);
    assert_eq!(fillet.tip, "Fillet: Needs a solid body");
    let join = bare.iter().find(|button| button.id == builtin::COMBINE_JOIN).unwrap();
    assert_eq!(join.tip, "Join: Needs two solid bodies");
    let sketch = bare.iter().find(|button| button.id == builtin::SKETCH).unwrap();
    assert!(sketch.enabled);
    assert_eq!(sketch.tip, "New Sketch");
    for button in bare.iter().filter(|button| !button.enabled) {
      assert!(button.tip.contains(": Needs"), "{}", button.tip);
    }
  }

  #[test]
  fn the_tooltip_has_the_shortcut_and_enabled_buttons_say_nothing_of_needs() {
    let registry = builtin::registry();
    let shown = buttons(&registry, &snapshot("block"), &|id| {
      (id == builtin::FILLET).then(|| "Ctrl+Shift+F".into())
    });
    let fillet = shown.iter().find(|button| button.id == builtin::FILLET).unwrap();
    assert!(fillet.enabled);
    assert_eq!(fillet.tip, "Fillet (Ctrl+Shift+F)");
    assert_eq!(
      tooltip("Fillet", Some("Ctrl+Shift+F"), "Needs a solid body", false),
      "Fillet (Ctrl+Shift+F): Needs a solid body"
    );
  }

  #[test]
  fn the_state_updates_only_when_the_buttons_or_the_visibility_change() {
    let registry = builtin::registry();
    let shown = Some(buttons(&registry, &empty(), &keys));
    let mut state = EditBarState::default();
    assert!(state.needs_update(&shown) && state.needs_update(&None));
    state.set(shown.clone(), Some(1));
    assert!(!state.needs_update(&shown));
    assert!(state.needs_update(&None));
    assert_eq!(state.buttons().map(<[EditButton]>::len), shown.as_ref().map(Vec::len));
    state.set(None, None);
    assert!(!state.needs_update(&None) && state.buttons().is_none());
    assert!(state.needs_update(&shown));
  }

  #[test]
  fn the_buttons_are_worked_out_again_only_for_another_document() {
    let mut state = EditBarState::default();
    assert!(state.needs_work(Some(1)) && state.needs_work(None));
    state.set(Some(Vec::new()), Some(1));
    assert!(!state.needs_work(Some(1)));
    assert!(state.needs_work(Some(2)) && state.needs_work(None));
    state.set(None, None);
    assert!(!state.needs_work(None) && state.needs_work(Some(1)));
  }

  #[test]
  fn a_shortcut_label_is_in_the_order_of_the_manual() {
    assert_eq!(normalise_shortcut("Shift+Ctrl+X"), "Ctrl+Shift+X");
    assert_eq!(normalise_shortcut("Alt+Ctrl+M"), "Ctrl+Alt+M");
    assert_eq!(normalise_shortcut("F1"), "F1");
  }
}
