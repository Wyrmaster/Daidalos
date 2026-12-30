//! The tool registry: every tool the user can start, with its id, label, symbolic icon, accelerator and a predicate
//! that says whether it can be started now. The window builds the `win.tool-<id>` actions and the Create/Edit menu from it,
//! so a later task adds a tool by registering one more `ToolDef` (see `builtin.rs`).

use daidalos_model::document::{StepId, StepKind};

use super::tool::Tool;
use crate::session::Snapshot;

/// Makes the tool that edits a step of the given kind, or none when the tool does not own that kind.
pub type EditTool = fn(&StepKind, StepId) -> Option<Box<dyn Tool>>;

/// Where a tool is offered: the Create/Edit menu, the Create/Edit bar, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
  Both,
  /// The menu only (Combine: the bar has its Join, Cut and Intersect presets instead).
  Menu,
  /// The bar only (the Combine presets).
  Bar,
}

pub struct ToolDef {
  /// Used in the action name `win.tool-<id>`.
  pub id: &'static str,
  pub label: &'static str,
  /// A symbolic icon name (bundled ones are in `data/icons`).
  pub icon: &'static str,
  /// An application accelerator in GTK syntax; every one carries a modifier because plain keys belong to text fields.
  pub accel: Option<&'static str>,
  /// The heading of its group in the Create/Edit menu.
  pub section: &'static str,
  /// Where the tool is offered.
  pub show: Show,
  /// What the tool needs, said in the tooltip of its bar button when `enabled` is false ("Needs a solid body").
  pub needs: &'static str,
  /// Whether the tool can be started with this document (a feature needs a profile, for example).
  pub enabled: fn(&Snapshot) -> bool,
  pub create: fn() -> Box<dyn Tool>,
  /// Makes the tool that edits `step` when this tool owns steps of that kind.
  pub edit: Option<EditTool>,
}

#[derive(Default)]
pub struct ToolRegistry {
  defs: Vec<ToolDef>,
}

impl ToolRegistry {
  pub fn new() -> Self {
    Self::default()
  }

  /// Adds a tool; a repeated id replaces the earlier one.
  pub fn register(&mut self, def: ToolDef) {
    self.defs.retain(|known| known.id != def.id);
    self.defs.push(def);
  }

  pub fn defs(&self) -> &[ToolDef] {
    &self.defs
  }

  /// The tools of the Create/Edit menu.
  pub fn menu_defs(&self) -> impl Iterator<Item = &ToolDef> {
    self.defs.iter().filter(|def| def.show != Show::Bar)
  }

  /// The tools of the Create/Edit bar, in the order of the menu with the Combine presets in place of Combine.
  pub fn bar_defs(&self) -> impl Iterator<Item = &ToolDef> {
    self.defs.iter().filter(|def| def.show != Show::Menu)
  }

  pub fn get(&self, id: &str) -> Option<&ToolDef> {
    self.defs.iter().find(|def| def.id == id)
  }

  /// The tool that edits an existing step, when a registered tool owns that kind of step.
  pub fn editing(&self, kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
    self
      .defs
      .iter()
      .find_map(|def| def.edit.and_then(|edit| edit(kind, step)))
  }

  /// The ids of the sections in the order they first appear.
  pub fn sections(&self) -> Vec<&'static str> {
    let mut sections: Vec<&'static str> = Vec::new();
    for def in self.menu_defs() {
      if !sections.contains(&def.section) {
        sections.push(def.section);
      }
    }
    sections
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::tools::builtin;

  fn def(id: &'static str, section: &'static str) -> ToolDef {
    ToolDef {
      id,
      label: "A tool",
      icon: "list-add-symbolic",
      accel: None,
      section,
      show: Show::Both,
      needs: "",
      enabled: |_| true,
      create: || builtin::extrude_tool(),
      edit: None,
    }
  }

  #[test]
  fn tools_are_found_by_id_and_a_repeated_id_replaces() {
    let mut registry = ToolRegistry::new();
    registry.register(def("a", "Solid"));
    registry.register(def("b", "Sketch"));
    registry.register(def("a", "Sketch"));
    assert_eq!(registry.defs().len(), 2);
    assert_eq!(registry.get("a").map(|def| def.section), Some("Sketch"));
    assert!(registry.get("missing").is_none());
  }

  #[test]
  fn sections_keep_the_order_of_first_use() {
    let mut registry = ToolRegistry::new();
    registry.register(def("a", "Solid"));
    registry.register(def("b", "Sketch"));
    registry.register(def("c", "Solid"));
    assert_eq!(registry.sections(), ["Solid", "Sketch"]);
  }

  /// Every accelerator is unique, carries a modifier (plain keys belong to text fields), and none is one of the combinations
  /// that IBus or GTK text entries take for themselves (Ctrl+Shift+E is IBus's emoji entry, Ctrl+Shift+U unicode).
  #[test]
  fn the_builtin_accelerators_are_unique_with_modifiers_and_free_of_input_method_keys() {
    let registry = builtin::registry();
    let accels: Vec<&str> = registry.defs().iter().filter_map(|def| def.accel).collect();
    for (index, accel) in accels.iter().enumerate() {
      assert!(accel.starts_with("<Ctrl>"), "{accel}");
      assert!(!accels[index + 1..].contains(accel), "{accel} is used twice");
      assert!(
        !["<Ctrl><Shift>e", "<Ctrl><Shift>u", "<Ctrl><Shift>i"].contains(accel),
        "{accel}"
      );
    }
    assert_eq!(
      registry.get("extrude").and_then(|def| def.accel),
      Some("<Ctrl><Shift>x")
    );
  }

  #[test]
  fn the_menu_keeps_one_combine_and_the_bar_has_its_three_presets() {
    let registry = builtin::registry();
    let menu: Vec<&str> = registry.menu_defs().map(|def| def.id).collect();
    let bar: Vec<&str> = registry.bar_defs().map(|def| def.id).collect();
    assert!(menu.contains(&"combine") && !bar.contains(&"combine"));
    for preset in ["combine-join", "combine-cut", "combine-intersect"] {
      assert!(bar.contains(&preset) && !menu.contains(&preset), "{preset}");
      let def = registry.get(preset).unwrap();
      assert!(def.accel.is_none() && def.edit.is_none());
      assert_eq!(def.needs, "Needs two solid bodies");
    }
    assert_eq!(
      registry.sections(),
      ["Sketch", "Solid", "Modify", "Transform", "Construct"]
    );
  }

  #[test]
  fn every_tool_that_needs_something_says_what() {
    let registry = builtin::registry();
    for def in registry
      .defs()
      .iter()
      .filter(|def| def.id != "sketch" && def.id != "plane" && def.id != "axis")
    {
      assert!(def.needs.starts_with("Needs"), "{} says {:?}", def.id, def.needs);
    }
  }

  #[test]
  fn the_builtin_extrude_needs_a_profile_and_edits_extrude_steps() {
    use crate::viewport::demo::build_demo;
    let registry = builtin::registry();
    let extrude = registry.get("extrude").unwrap();
    assert!(extrude.accel.is_some());
    let model = build_demo("block").unwrap();
    let with_profile = Snapshot {
      document: model.document().clone(),
      model: Some(model.clone()),
      view: Default::default(),
    };
    let empty = Snapshot {
      document: std::sync::Arc::new(daidalos_model::document::Document::new()),
      model: None,
      view: Default::default(),
    };
    assert!((extrude.enabled)(&with_profile));
    assert!(!(extrude.enabled)(&empty));
    let step = model
      .document()
      .timeline()
      .iter()
      .find(|step| matches!(step.kind, StepKind::Extrude(_)))
      .unwrap();
    assert!(registry.editing(&step.kind, step.id).is_some());
    let sketch = model.document().timeline().first().unwrap();
    assert!(
      registry.editing(&sketch.kind, sketch.id).is_some(),
      "a sketch opens in sketch mode"
    );
  }

  /// The dialogs of T-39 are in the Modify, Transform and Construct sections, with a symbolic icon each, and know their steps.
  #[test]
  fn the_modify_transform_and_construct_dialogs_are_registered_and_enabled_by_what_they_need() {
    use crate::viewport::demo::build_demo;
    use daidalos_model::document::Document;
    let registry = builtin::registry();
    assert_eq!(
      registry.sections(),
      ["Sketch", "Solid", "Modify", "Transform", "Construct"]
    );
    let wanted = [
      ("fillet", "Modify"),
      ("chamfer", "Modify"),
      ("shell", "Modify"),
      ("hole", "Modify"),
      ("draft", "Modify"),
      ("mirror", "Transform"),
      ("pattern", "Transform"),
      ("move", "Transform"),
      ("scale", "Transform"),
      ("plane", "Construct"),
      ("axis", "Construct"),
    ];
    let model = build_demo("block").unwrap();
    let with_body = Snapshot {
      document: model.document().clone(),
      model: Some(model),
      view: Default::default(),
    };
    let empty = Snapshot {
      document: std::sync::Arc::new(Document::new()),
      model: None,
      view: Default::default(),
    };
    for (id, section) in wanted {
      let def = registry.get(id).unwrap_or_else(|| panic!("{id} is registered"));
      assert_eq!(def.section, section, "{id}");
      assert!(
        def.icon.starts_with("daidalos-") && def.icon.ends_with("-symbolic"),
        "{id}: {}",
        def.icon
      );
      assert!(def.edit.is_some(), "{id} edits its steps");
      assert!((def.enabled)(&with_body), "{id} works with a body");
      let needs_nothing = section == "Construct";
      assert_eq!((def.enabled)(&empty), needs_nothing, "{id} on an empty document");
    }
    let fillet = StepKind::Fillet(daidalos_model::document::EdgeDressUp {
      body: daidalos_model::document::BodyId(1),
      edges: Vec::new(),
      size: daidalos_model::document::Expression::new("1 mm").unwrap(),
    });
    assert!(registry.editing(&fillet, StepId(1)).is_some());
  }
}
