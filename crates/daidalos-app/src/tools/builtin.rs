//! The tools that ship with the application. Later tasks add theirs here: constraints (T-36),
//! the other feature dialogs (T-38, T-39).

use std::rc::Rc;

use daidalos_model::document::{StepId, StepKind};

use super::feature::FeatureTool;
use super::registry::{ToolDef, ToolRegistry};
use super::tool::Tool;
use crate::forms::extrude::ExtrudeEditor;
use crate::forms::profiles::profiles_of;
use crate::sketching::tool::SketchTool;

pub const EXTRUDE: &str = "extrude";
pub const SKETCH: &str = crate::sketching::tool::ID;

pub fn extrude_tool() -> Box<dyn Tool> {
  FeatureTool::create(EXTRUDE, Rc::new(ExtrudeEditor))
}

fn edit_extrude(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  matches!(kind, StepKind::Extrude(_))
    .then(|| FeatureTool::edit(EXTRUDE, Rc::new(ExtrudeEditor), step) as Box<dyn Tool>)
}

fn edit_sketch(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  matches!(kind, StepKind::Sketch(_)).then(|| SketchTool::edit(step))
}

pub fn registry() -> ToolRegistry {
  let mut registry = ToolRegistry::new();
  registry.register(ToolDef {
    id: SKETCH,
    label: "New Sketch",
    icon: "document-edit-symbolic",
    accel: Some("<Ctrl><Alt>s"),
    section: "Sketch",
    enabled: |_| true,
    create: SketchTool::create,
    edit: Some(edit_sketch),
  });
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
