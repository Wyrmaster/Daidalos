//! Steps of the timeline.

use serde::{Deserialize, Serialize};

use super::feature::{
  CombineStep, ConstructionAxisStep, ConstructionPlaneStep, DraftStep, EdgeDressUp, ExtrudeStep, HoleStep,
  ImportedStep, LoftStep, MirrorStep, MoveStep, PatternStep, RevolveStep, ScaleStep, ShellStep, SketchStep, SweepStep,
};
use super::ids::StepId;
use super::references::{Collector, StepPayload};

/// Declares [`StepKind`] from one list so the dispatch methods are generated (a hand-written `match` over every kind
/// would be as complex as the list is long). To add a kind: write its payload type, implement [`StepPayload`] and add
/// one line here.
macro_rules! step_kinds {
  ($($(#[$doc:meta])* $variant:ident($payload:ty) $name:literal $method:ident,)*) => {
    /// What a step is.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum StepKind {
      $($(#[$doc])* $variant($payload),)*
    }

    impl StepKind {
      /// The number of kinds of steps.
      pub const COUNT: usize = [$($name),*].len();

      /// The name used for new steps of this kind (`Extrude`, then `Extrude 2` and so on).
      pub fn default_name(&self) -> &'static str {
        match self {
          $(Self::$variant(_) => $name,)*
        }
      }

      fn payload(&self) -> &dyn StepPayload {
        match self {
          $(Self::$variant(payload) => payload,)*
        }
      }

      /// Calls the method of `visitor` that handles this kind of step.
      pub fn accept<V: StepVisitor>(&self, visitor: &mut V) -> V::Output {
        match self {
          $(Self::$variant(payload) => visitor.$method(payload),)*
        }
      }
    }

    /// One method per kind of step; [`StepKind::accept`] picks the right one. The rebuild engine implements it, so a
    /// new kind of step cannot be forgotten there (the compiler asks for the method).
    pub trait StepVisitor {
      /// What every method returns.
      type Output;

      $(
        #[doc = concat!("Handles a `", $name, "` step.")]
        fn $method(&mut self, step: &$payload) -> Self::Output;
      )*
    }
  };
}

step_kinds! {
  /// A sketch.
  Sketch(SketchStep) "Sketch" sketch,
  /// Extrude.
  Extrude(ExtrudeStep) "Extrude" extrude,
  /// Revolve.
  Revolve(RevolveStep) "Revolve" revolve,
  /// Sweep.
  Sweep(SweepStep) "Sweep" sweep,
  /// Loft.
  Loft(LoftStep) "Loft" loft,
  /// Fillet.
  Fillet(EdgeDressUp) "Fillet" fillet,
  /// Chamfer.
  Chamfer(EdgeDressUp) "Chamfer" chamfer,
  /// Shell.
  Shell(ShellStep) "Shell" shell,
  /// Holes.
  Hole(HoleStep) "Hole" hole,
  /// Draft.
  Draft(DraftStep) "Draft" draft,
  /// Mirror.
  Mirror(MirrorStep) "Mirror" mirror,
  /// Pattern.
  Pattern(PatternStep) "Pattern" pattern,
  /// Move and rotate.
  Move(MoveStep) "Move" move_bodies,
  /// Scale.
  Scale(ScaleStep) "Scale" scale,
  /// Combine.
  Combine(CombineStep) "Combine" combine,
  /// Construction plane.
  ConstructionPlane(ConstructionPlaneStep) "Plane" construction_plane,
  /// Construction axis.
  ConstructionAxis(ConstructionAxisStep) "Axis" construction_axis,
  /// Imported solid.
  Imported(ImportedStep) "Import" imported,
}

impl StepKind {
  /// Everything this step refers to.
  pub fn references(&self) -> super::references::References {
    let mut collector = Collector::default();
    self.payload().collect(&mut collector);
    collector.finish()
  }
}

/// The state of a step after the last rebuild (or by the user).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "state", content = "message", rename_all = "snake_case")]
pub enum StepState {
  /// Built without problems.
  #[default]
  Ok,
  /// Switched off by the user; skipped by the rebuild.
  Suppressed,
  /// The last rebuild failed with this message.
  Error(String),
  /// An earlier step changed; this one has to be rebuilt.
  Stale,
}

/// The start of the message of a step that was flagged because a step it depended on was deleted.
pub const DELETED_DEPENDENCY: &str = "depends on deleted step";

/// The start of the message of a step that was flagged because a mesh body it used was removed.
pub const DELETED_BODY_DEPENDENCY: &str = "depends on deleted body";

impl StepState {
  /// Whether this is the flag set by deleting a step (or removing a mesh body) this one depended on. Such a step may
  /// hold references that no longer resolve (the user repairs or deletes it); every other step may not.
  pub fn is_flagged_deleted(&self) -> bool {
    matches!(
      self,
      Self::Error(message) if message.starts_with(DELETED_DEPENDENCY) || message.starts_with(DELETED_BODY_DEPENDENCY)
    )
  }

  /// Whether a step in this state may refer to steps or bodies that do not resolve: the deleted-dependency flag, and
  /// suppressed steps (they are not executed, so a flagged step can be suppressed). Bodies a step makes itself are
  /// always checked.
  pub fn may_have_dangling_references(&self) -> bool {
    self.is_flagged_deleted() || matches!(self, Self::Suppressed)
  }
}

/// A step: an id that never changes, a unique name, its state and what it does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
  /// The id.
  pub id: StepId,
  /// The name shown in the timeline; unique in the document.
  pub name: String,
  /// The state.
  #[serde(default)]
  pub state: StepState,
  /// The inputs.
  pub kind: StepKind,
}
