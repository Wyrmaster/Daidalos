//! The tools that ship with the application: sketching, the solid feature dialogs of T-38 (extrude, revolve, sweep,
//! loft, combine). Later tasks add theirs here (T-39).

use std::rc::Rc;

use daidalos_model::document::{StepId, StepKind};

use super::feature::FeatureTool;
use super::registry::{ToolDef, ToolRegistry};
use super::tool::Tool;
use crate::forms::candidates;
use crate::forms::combine::CombineEditor;
use crate::forms::editor::StepEditor;
use crate::forms::extrude::ExtrudeEditor;
use crate::forms::loft::LoftEditor;
use crate::forms::profiles::profiles_of;
use crate::forms::revolve::RevolveEditor;
use crate::forms::sweep::SweepEditor;
use crate::session::Snapshot;
use crate::sketching::tool::SketchTool;

pub const EXTRUDE: &str = "extrude";
pub const REVOLVE: &str = "revolve";
pub const SWEEP: &str = "sweep";
pub const LOFT: &str = "loft";
pub const COMBINE: &str = "combine";
pub const SKETCH: &str = crate::sketching::tool::ID;

pub fn extrude_tool() -> Box<dyn Tool> {
  FeatureTool::create(EXTRUDE, Rc::new(ExtrudeEditor))
}

fn revolve_tool() -> Box<dyn Tool> {
  FeatureTool::create(REVOLVE, Rc::new(RevolveEditor))
}

fn sweep_tool() -> Box<dyn Tool> {
  FeatureTool::create(SWEEP, Rc::new(SweepEditor))
}

fn loft_tool() -> Box<dyn Tool> {
  FeatureTool::create(LOFT, Rc::new(LoftEditor))
}

fn combine_tool() -> Box<dyn Tool> {
  FeatureTool::create(COMBINE, Rc::new(CombineEditor))
}

/// The tool that edits `step` when `matching` says the step is of its kind.
fn edit_with(id: &'static str, editor: Rc<dyn StepEditor>, matching: bool, step: StepId) -> Option<Box<dyn Tool>> {
  matching.then(|| FeatureTool::edit(id, editor, step) as Box<dyn Tool>)
}

fn edit_extrude(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  edit_with(
    EXTRUDE,
    Rc::new(ExtrudeEditor),
    matches!(kind, StepKind::Extrude(_)),
    step,
  )
}

fn edit_revolve(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  edit_with(
    REVOLVE,
    Rc::new(RevolveEditor),
    matches!(kind, StepKind::Revolve(_)),
    step,
  )
}

fn edit_sweep(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  edit_with(SWEEP, Rc::new(SweepEditor), matches!(kind, StepKind::Sweep(_)), step)
}

fn edit_loft(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  edit_with(LOFT, Rc::new(LoftEditor), matches!(kind, StepKind::Loft(_)), step)
}

fn edit_combine(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  edit_with(
    COMBINE,
    Rc::new(CombineEditor),
    matches!(kind, StepKind::Combine(_)),
    step,
  )
}

fn edit_sketch(kind: &StepKind, step: StepId) -> Option<Box<dyn Tool>> {
  matches!(kind, StepKind::Sketch(_)).then(|| SketchTool::edit(step))
}

fn has_profile(snapshot: &Snapshot) -> bool {
  !profiles_of(&snapshot.document).is_empty()
}

/// A sweep needs a profile and a path to run along.
fn can_sweep(snapshot: &Snapshot) -> bool {
  has_profile(snapshot) && !candidates::paths(&snapshot.document).is_empty()
}

fn can_loft(snapshot: &Snapshot) -> bool {
  profiles_of(&snapshot.document).len() >= 2
}

/// A combine needs two solid bodies.
fn can_combine(snapshot: &Snapshot) -> bool {
  candidates::bodies(&snapshot.document).len() >= 2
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
  let solid = |id, label, icon, accel, enabled, create, edit| ToolDef {
    id,
    label,
    icon,
    accel: Some(accel),
    section: "Solid",
    enabled,
    create,
    edit: Some(edit),
  };
  registry.register(solid(
    EXTRUDE,
    "Extrude",
    "daidalos-extrude-symbolic",
    "<Ctrl><Shift>x",
    has_profile as fn(&Snapshot) -> bool,
    extrude_tool as fn() -> Box<dyn Tool>,
    edit_extrude as super::registry::EditTool,
  ));
  registry.register(solid(
    REVOLVE,
    "Revolve",
    "daidalos-revolve-symbolic",
    "<Ctrl><Shift>r",
    has_profile,
    revolve_tool,
    edit_revolve,
  ));
  registry.register(solid(
    SWEEP,
    "Sweep",
    "daidalos-sweep-symbolic",
    "<Ctrl><Shift>w",
    can_sweep,
    sweep_tool,
    edit_sweep,
  ));
  registry.register(solid(
    LOFT,
    "Loft",
    "daidalos-loft-symbolic",
    "<Ctrl><Shift>l",
    can_loft,
    loft_tool,
    edit_loft,
  ));
  registry.register(solid(
    COMBINE,
    "Combine",
    "daidalos-combine-symbolic",
    "<Ctrl><Shift>b",
    can_combine,
    combine_tool,
    edit_combine,
  ));
  registry
}
