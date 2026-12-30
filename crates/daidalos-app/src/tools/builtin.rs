//! The tools that ship with the application: sketching, the solid feature dialogs of T-38 (extrude, revolve, sweep,
//! loft, combine). Later tasks add theirs here (T-39).

use std::rc::Rc;

use daidalos_model::document::{BodyId, BooleanOp, StepId, StepKind};

use super::feature::FeatureTool;
use super::registry::{Show, ToolDef, ToolRegistry};
use super::tool::Tool;
use crate::forms::candidates;
use crate::forms::combine::CombineEditor;
use crate::forms::construct::{AxisEditor, PlaneEditor};
use crate::forms::draft::DraftEditor;
use crate::forms::dressup::DressUpEditor;
use crate::forms::editor::StepEditor;
use crate::forms::extrude::ExtrudeEditor;
use crate::forms::field::RefValue;
use crate::forms::hole::HoleEditor;
use crate::forms::loft::LoftEditor;
use crate::forms::mirror::MirrorEditor;
use crate::forms::pattern::PatternEditor;
use crate::forms::profiles::profiles_of;
use crate::forms::revolve::RevolveEditor;
use crate::forms::shell::ShellEditor;
use crate::forms::sweep::SweepEditor;
use crate::forms::transform::{MoveEditor, ScaleEditor};
use crate::session::Snapshot;
use crate::sketching::tool::SketchTool;

pub const EXTRUDE: &str = "extrude";
pub const REVOLVE: &str = "revolve";
pub const SWEEP: &str = "sweep";
pub const LOFT: &str = "loft";
pub const COMBINE: &str = "combine";
pub const COMBINE_JOIN: &str = "combine-join";
pub const COMBINE_CUT: &str = "combine-cut";
pub const COMBINE_INTERSECT: &str = "combine-intersect";
pub const FILLET: &str = "fillet";
pub const CHAMFER: &str = "chamfer";
pub const SHELL: &str = "shell";
pub const HOLE: &str = "hole";
pub const DRAFT: &str = "draft";
pub const MIRROR: &str = "mirror";
pub const PATTERN: &str = "pattern";
pub const MOVE: &str = "move";
pub const SCALE: &str = "scale";
pub const PLANE: &str = "plane";
pub const AXIS: &str = "axis";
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
  FeatureTool::create(COMBINE, Rc::new(CombineEditor::default()))
}

/// The Combine dialog with its operation set (the Join, Cut and Intersect buttons of the bar).
fn combine_preset(id: &'static str, operation: BooleanOp) -> Box<dyn Tool> {
  FeatureTool::create(id, Rc::new(CombineEditor::new(operation)))
}

/// One of the Combine buttons of the bar.
struct Preset {
  id: &'static str,
  label: &'static str,
  operation: BooleanOp,
}

const COMBINE_PRESETS: [Preset; 3] = [
  Preset {
    id: COMBINE_JOIN,
    label: "Join",
    operation: BooleanOp::Join,
  },
  Preset {
    id: COMBINE_CUT,
    label: "Cut",
    operation: BooleanOp::Cut,
  },
  Preset {
    id: COMBINE_INTERSECT,
    label: "Intersect",
    operation: BooleanOp::Intersect,
  },
];

impl Preset {
  fn def(&self) -> ToolDef {
    ToolDef {
      id: self.id,
      label: self.label,
      icon: "daidalos-combine-symbolic",
      accel: None,
      section: "Solid",
      show: Show::Bar,
      needs: needs_of(self.id),
      enabled: can_combine,
      create: match self.operation {
        BooleanOp::Join => || combine_preset(COMBINE_JOIN, BooleanOp::Join),
        BooleanOp::Cut => || combine_preset(COMBINE_CUT, BooleanOp::Cut),
        BooleanOp::Intersect => || combine_preset(COMBINE_INTERSECT, BooleanOp::Intersect),
      },
      edit: None,
    }
  }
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
    Rc::new(CombineEditor::default()),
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

/// The solid bodies that exist in the built model: a body of a suppressed or rolled-back step stays in the document but
/// is not built (the same rule as the browser and the viewport use).
pub fn built_solids(snapshot: &Snapshot) -> Vec<BodyId> {
  let Some(model) = &snapshot.model else {
    return Vec::new();
  };
  candidates::bodies(&snapshot.document)
    .into_iter()
    .filter_map(|(_, value)| match value {
      RefValue::Body(id) => Some(id),
      _ => None,
    })
    .filter(|id| model.body(*id).is_some())
    .collect()
}

/// A combine needs two built solid bodies.
pub fn can_combine(snapshot: &Snapshot) -> bool {
  built_solids(snapshot).len() >= 2
}

/// The modification dialogs work on a built solid body.
fn has_solid(snapshot: &Snapshot) -> bool {
  !built_solids(snapshot).is_empty()
}

/// Move and scale also work on built imported mesh bodies.
fn has_body(snapshot: &Snapshot) -> bool {
  let Some(model) = &snapshot.model else {
    return false;
  };
  snapshot
    .document
    .bodies()
    .iter()
    .any(|body| model.body(body.id).is_some() || model.mesh(body.id).is_some())
}

fn always(_: &Snapshot) -> bool {
  true
}

/// One entry of the Modify, Transform and Construct sections of the Create/Edit menu.
struct Dialog {
  id: &'static str,
  label: &'static str,
  accel: &'static str,
  section: &'static str,
  enabled: fn(&Snapshot) -> bool,
  create: fn() -> Box<dyn Tool>,
  edit: super::registry::EditTool,
}

impl Dialog {
  fn def(self) -> ToolDef {
    ToolDef {
      id: self.id,
      label: self.label,
      icon: ICONS
        .iter()
        .find(|(id, _)| *id == self.id)
        .map_or("list-add-symbolic", |(_, icon)| icon),
      accel: Some(self.accel),
      section: self.section,
      show: Show::Both,
      needs: needs_of(self.id),
      enabled: self.enabled,
      create: self.create,
      edit: Some(self.edit),
    }
  }
}

/// What a tool needs before it can start, for the tooltip of its disabled button in the Create/Edit bar.
fn needs_of(id: &str) -> &'static str {
  match id {
    EXTRUDE | REVOLVE => "Needs a sketch with a closed region",
    SWEEP => "Needs a profile and a path",
    LOFT => "Needs two closed regions",
    COMBINE | COMBINE_JOIN | COMBINE_CUT | COMBINE_INTERSECT => "Needs two solid bodies",
    MOVE | SCALE => "Needs a body",
    FILLET | CHAMFER | SHELL | HOLE | DRAFT | MIRROR | PATTERN => "Needs a solid body",
    _ => "",
  }
}

/// The symbolic icons of the dialogs of T-39 (`data/icons`).
const ICONS: [(&str, &str); 11] = [
  (FILLET, "daidalos-fillet-symbolic"),
  (CHAMFER, "daidalos-chamfer-symbolic"),
  (SHELL, "daidalos-shell-symbolic"),
  (HOLE, "daidalos-hole-symbolic"),
  (DRAFT, "daidalos-draft-symbolic"),
  (MIRROR, "daidalos-mirror-symbolic"),
  (PATTERN, "daidalos-pattern-symbolic"),
  (MOVE, "daidalos-move-symbolic"),
  (SCALE, "daidalos-scale-symbolic"),
  (PLANE, "daidalos-plane-symbolic"),
  (AXIS, "daidalos-axis-symbolic"),
];

/// Fillet, Chamfer, Shell, Hole and Draft: change one body.
fn modify_dialogs() -> Vec<Dialog> {
  vec![
    Dialog {
      id: FILLET,
      label: "Fillet",
      accel: "<Ctrl><Shift>f",
      section: "Modify",
      enabled: has_solid,
      create: || FeatureTool::create(FILLET, Rc::new(DressUpEditor::fillet())),
      edit: |kind, step| {
        edit_with(
          FILLET,
          Rc::new(DressUpEditor::fillet()),
          matches!(kind, StepKind::Fillet(_)),
          step,
        )
      },
    },
    Dialog {
      id: CHAMFER,
      label: "Chamfer",
      accel: "<Ctrl><Shift>h",
      section: "Modify",
      enabled: has_solid,
      create: || FeatureTool::create(CHAMFER, Rc::new(DressUpEditor::chamfer())),
      edit: |kind, step| {
        edit_with(
          CHAMFER,
          Rc::new(DressUpEditor::chamfer()),
          matches!(kind, StepKind::Chamfer(_)),
          step,
        )
      },
    },
    Dialog {
      id: SHELL,
      label: "Shell",
      accel: "<Ctrl><Shift>t",
      section: "Modify",
      enabled: has_solid,
      create: || FeatureTool::create(SHELL, Rc::new(ShellEditor)),
      edit: |kind, step| edit_with(SHELL, Rc::new(ShellEditor), matches!(kind, StepKind::Shell(_)), step),
    },
    Dialog {
      id: HOLE,
      label: "Hole",
      accel: "<Ctrl><Alt>h",
      section: "Modify",
      enabled: has_solid,
      create: || FeatureTool::create(HOLE, Rc::new(HoleEditor)),
      edit: |kind, step| edit_with(HOLE, Rc::new(HoleEditor), matches!(kind, StepKind::Hole(_)), step),
    },
    Dialog {
      id: DRAFT,
      label: "Draft",
      accel: "<Ctrl><Shift>d",
      section: "Modify",
      enabled: has_solid,
      create: || FeatureTool::create(DRAFT, Rc::new(DraftEditor)),
      edit: |kind, step| edit_with(DRAFT, Rc::new(DraftEditor), matches!(kind, StepKind::Draft(_)), step),
    },
  ]
}

/// Mirror, Pattern, Move and Scale.
fn transform_dialogs() -> Vec<Dialog> {
  vec![
    Dialog {
      id: MIRROR,
      label: "Mirror",
      accel: "<Ctrl><Shift>m",
      section: "Transform",
      enabled: has_solid,
      create: || FeatureTool::create(MIRROR, Rc::new(MirrorEditor)),
      edit: |kind, step| edit_with(MIRROR, Rc::new(MirrorEditor), matches!(kind, StepKind::Mirror(_)), step),
    },
    Dialog {
      id: PATTERN,
      label: "Pattern",
      accel: "<Ctrl><Shift>p",
      section: "Transform",
      enabled: has_solid,
      create: || FeatureTool::create(PATTERN, Rc::new(PatternEditor)),
      edit: |kind, step| {
        edit_with(
          PATTERN,
          Rc::new(PatternEditor),
          matches!(kind, StepKind::Pattern(_)),
          step,
        )
      },
    },
    Dialog {
      id: MOVE,
      label: "Move / Copy",
      accel: "<Ctrl><Alt>m",
      section: "Transform",
      enabled: has_body,
      create: || FeatureTool::create(MOVE, Rc::new(MoveEditor)),
      edit: |kind, step| edit_with(MOVE, Rc::new(MoveEditor), matches!(kind, StepKind::Move(_)), step),
    },
    Dialog {
      id: SCALE,
      label: "Scale",
      accel: "<Ctrl><Alt>c",
      section: "Transform",
      enabled: has_body,
      create: || FeatureTool::create(SCALE, Rc::new(ScaleEditor)),
      edit: |kind, step| edit_with(SCALE, Rc::new(ScaleEditor), matches!(kind, StepKind::Scale(_)), step),
    },
  ]
}

/// Construction plane and axis.
fn construct_dialogs() -> Vec<Dialog> {
  vec![
    Dialog {
      id: PLANE,
      label: "Construction Plane",
      accel: "<Ctrl><Alt>p",
      section: "Construct",
      enabled: always,
      create: || FeatureTool::create(PLANE, Rc::new(PlaneEditor)),
      edit: |kind, step| {
        edit_with(
          PLANE,
          Rc::new(PlaneEditor),
          matches!(kind, StepKind::ConstructionPlane(_)),
          step,
        )
      },
    },
    Dialog {
      id: AXIS,
      label: "Construction Axis",
      accel: "<Ctrl><Alt>a",
      section: "Construct",
      enabled: always,
      create: || FeatureTool::create(AXIS, Rc::new(AxisEditor)),
      edit: |kind, step| {
        edit_with(
          AXIS,
          Rc::new(AxisEditor),
          matches!(kind, StepKind::ConstructionAxis(_)),
          step,
        )
      },
    },
  ]
}

pub fn registry() -> ToolRegistry {
  let mut registry = ToolRegistry::new();
  registry.register(ToolDef {
    id: SKETCH,
    label: "New Sketch",
    icon: "document-edit-symbolic",
    accel: Some("<Ctrl><Alt>s"),
    section: "Sketch",
    show: Show::Both,
    needs: "",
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
    show: Show::Both,
    needs: needs_of(id),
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
  // The menu keeps one Combine; the bar has the three presets in its place.
  registry.register(ToolDef {
    show: Show::Menu,
    ..solid(
      COMBINE,
      "Combine",
      "daidalos-combine-symbolic",
      "<Ctrl><Shift>b",
      can_combine,
      combine_tool as fn() -> Box<dyn Tool>,
      edit_combine as super::registry::EditTool,
    )
  });
  for preset in COMBINE_PRESETS {
    registry.register(preset.def());
  }
  for dialog in modify_dialogs()
    .into_iter()
    .chain(transform_dialogs())
    .chain(construct_dialogs())
  {
    registry.register(dialog.def());
  }
  registry
}
