//! The Create/Edit bar along the top of the work area (FR-20; pure): one button per tool of the Create/Edit menu, with
//! Combine as Join, Cut and Intersect. This module says which buttons there are and how they look (label, tooltip with
//! the shortcut, disabled with the reason); `ui.rs` builds the widgets and rebuilds them only when the buttons changed.

use std::sync::{Arc, Weak};

use daidalos_model::document::Document;
use daidalos_model::rebuild::Model;

use super::registry::ToolRegistry;
use crate::session::Snapshot;

/// The top margin of the bar in the work area, and the height it takes (flat icon buttons in an OSD box, as drawn).
pub const BAR_TOP: i32 = 10;
pub const BAR_HEIGHT: i32 = 42;

/// The top margin of what else stands at the top left of the work area (the Measure card): below the bar with a gap, so
/// the bar never covers it.
pub const BELOW_BAR: i32 = BAR_TOP + BAR_HEIGHT + 10;

const _: () = assert!(
  BELOW_BAR >= BAR_TOP + BAR_HEIGHT + 8,
  "what stands below the bar clears it with a gap"
);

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

/// What the bar shows: nothing known yet, hidden, or these buttons.
#[derive(Debug, Default)]
pub struct EditBarState {
  shown: Option<Option<Vec<EditButton>>>,
  /// The document (by identity) the buttons were worked out for. A `Weak` keeps the allocation reserved, so the address
  /// of a document that is gone cannot be taken by a new one and mistaken for it.
  document: Option<Weak<Document>>,
  /// The built model the same way: Join, Cut and the modification buttons depend on the solids that are built, and the
  /// model arrives after the document (an undo shows the document first).
  model: Option<Weak<Model>>,
}

impl EditBarState {
  /// Whether the widgets must change to show `wanted` (`None`: the bar is hidden).
  pub fn needs_update(&self, wanted: &Option<Vec<EditButton>>) -> bool {
    self.shown.as_ref() != Some(wanted)
  }

  /// Whether the buttons have to be worked out again: `document` is the document of a visible bar (`None`: hidden).
  pub fn needs_work(&self, document: Option<&Arc<Document>>, model: Option<&Arc<Model>>) -> bool {
    let same_document = match (&self.document, document) {
      (None, None) => true,
      (Some(known), Some(document)) => known.ptr_eq(&Arc::downgrade(document)),
      _ => false,
    };
    let same_model = match (&self.model, model) {
      (None, None) => true,
      (Some(known), Some(model)) => known.ptr_eq(&Arc::downgrade(model)),
      _ => false,
    };
    self.shown.is_none() || !same_document || !same_model
  }

  /// Forgets what is shown, so the next `needs_work` asks for the buttons again (the keys in the tooltips changed).
  pub fn forget(&mut self) {
    self.shown = None;
  }

  pub fn set(&mut self, shown: Option<Vec<EditButton>>, document: Option<&Arc<Document>>, model: Option<&Arc<Model>>) {
    self.shown = Some(shown);
    self.document = document.map(Arc::downgrade);
    self.model = model.map(Arc::downgrade);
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
      model: Some(model),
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
    state.set(shown.clone(), Some(&doc()), None);
    assert!(!state.needs_update(&shown));
    assert!(state.needs_update(&None));
    assert_eq!(state.buttons().map(<[EditButton]>::len), shown.as_ref().map(Vec::len));
    state.set(None, None, None);
    assert!(!state.needs_update(&None) && state.buttons().is_none());
    assert!(state.needs_update(&shown));
  }

  fn doc() -> Arc<Document> {
    Arc::new(Document::new())
  }

  #[test]
  fn the_buttons_are_worked_out_again_only_for_another_document() {
    let (first, second) = (doc(), doc());
    let mut state = EditBarState::default();
    assert!(state.needs_work(Some(&first), None) && state.needs_work(None, None));
    state.set(Some(Vec::new()), Some(&first), None);
    assert!(!state.needs_work(Some(&first), None));
    assert!(state.needs_work(Some(&second), None) && state.needs_work(None, None));
    state.set(None, None, None);
    assert!(!state.needs_work(None, None) && state.needs_work(Some(&first), None));
  }

  #[test]
  fn a_new_document_is_not_mistaken_for_a_freed_one_that_had_its_address() {
    let mut state = EditBarState::default();
    let old = doc();
    state.set(Some(Vec::new()), Some(&old), None);
    drop(old);
    for _ in 0..64 {
      assert!(state.needs_work(Some(&doc()), None));
    }
  }

  #[test]
  fn the_buttons_are_worked_out_again_when_the_model_arrives_after_the_document() {
    let document = doc();
    let (first, second) = (build_demo("bracket").unwrap(), build_demo("bracket").unwrap());
    let mut state = EditBarState::default();
    state.set(Some(Vec::new()), Some(&document), None);
    assert!(
      state.needs_work(Some(&document), Some(&first)),
      "the model came after the buttons were worked out"
    );
    state.set(Some(Vec::new()), Some(&document), Some(&first));
    assert!(!state.needs_work(Some(&document), Some(&first)));
    assert!(state.needs_work(Some(&document), Some(&second)) && state.needs_work(Some(&document), None));
  }
}
