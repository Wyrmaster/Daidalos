//! The tool registry: every tool the user can start, with its id, label, symbolic icon, accelerator and a predicate
//! that says whether it can be started now. The window builds the `win.tool-<id>` actions and the Create menu from it,
//! so a later task adds a tool by registering one more `ToolDef` (see `builtin.rs`).

use daidalos_model::document::{StepId, StepKind};

use super::tool::Tool;
use crate::session::Snapshot;

/// Makes the tool that edits a step of the given kind, or none when the tool does not own that kind.
pub type EditTool = fn(&StepKind, StepId) -> Option<Box<dyn Tool>>;

pub struct ToolDef {
  /// Used in the action name `win.tool-<id>`.
  pub id: &'static str,
  pub label: &'static str,
  /// A symbolic icon name (bundled ones are in `data/icons`).
  pub icon: &'static str,
  /// An application accelerator in GTK syntax; every one carries a modifier because plain keys belong to text fields.
  pub accel: Option<&'static str>,
  /// The heading of its group in the Create menu.
  pub section: &'static str,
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
    for def in &self.defs {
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
}
