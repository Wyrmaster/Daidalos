//! The tools that ship with the application. Later tasks add theirs here: sketch tools (T-35), constraints (T-36),
//! the other feature dialogs (T-38, T-39).

use std::rc::Rc;

use daidalos_model::document::{StepId, StepKind};

use super::feature::FeatureTool;
use super::registry::{ToolDef, ToolRegistry};
use super::tool::Tool;
use crate::forms::extrude::ExtrudeEditor;
use crate::forms::profiles::profiles_of;

pub const EXTRUDE: &str = "extrude";

pub fn extrude_tool() -> Box<dyn Tool> {
  FeatureTool::create(EXTRUDE, Rc::new(ExtrudeEditor))
}

fn edit_extrude(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  matches!(kind, StepKind::Extrude(_))
    .then(|| FeatureTool::edit(EXTRUDE, Rc::new(ExtrudeEditor), step) as Box<dyn Tool>)
}

pub fn registry() -> ToolRegistry {
  let mut registry = ToolRegistry::new();
  registry.register(ToolDef {
    id: EXTRUDE,
    label: "Extrude",
    icon: "daidalos-extrude-symbolic",
    accel: Some("<Ctrl><Shift>e"),
    section: "Solid",
    enabled: |snapshot| !profiles_of(&snapshot.document).is_empty(),
    create: extrude_tool,
    edit: Some(edit_extrude),
  });
  registry
}
