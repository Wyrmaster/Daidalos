//! The execution of every kind of step: one small module per group, reached through [`StepVisitor`].

mod combine;
mod construction;
mod dressup;
mod feature;
mod path;
mod pattern;
mod profile;
mod project;
mod sketch;
mod transform;

use super::context::Exec;
use super::error::StepResult;
use crate::document::{
  CombineStep, ConstructionAxisStep, ConstructionPlaneStep, DraftStep, EdgeDressUp, ExtrudeStep, HoleStep,
  ImportedStep, LoftStep, MirrorStep, MoveStep, PatternStep, RevolveStep, ScaleStep, ShellStep, SketchStep,
  StepVisitor, SweepStep,
};

impl StepVisitor for Exec<'_> {
  type Output = StepResult<()>;

  fn sketch(&mut self, step: &SketchStep) -> StepResult<()> {
    sketch::run(self, step)
  }

  fn extrude(&mut self, step: &ExtrudeStep) -> StepResult<()> {
    feature::extrude(self, step)
  }

  fn revolve(&mut self, step: &RevolveStep) -> StepResult<()> {
    feature::revolve(self, step)
  }

  fn sweep(&mut self, step: &SweepStep) -> StepResult<()> {
    feature::sweep(self, step)
  }

  fn loft(&mut self, step: &LoftStep) -> StepResult<()> {
    feature::loft(self, step)
  }

  fn fillet(&mut self, step: &EdgeDressUp) -> StepResult<()> {
    dressup::fillet(self, step)
  }

  fn chamfer(&mut self, step: &EdgeDressUp) -> StepResult<()> {
    dressup::chamfer(self, step)
  }

  fn shell(&mut self, step: &ShellStep) -> StepResult<()> {
    dressup::shell(self, step)
  }

  fn hole(&mut self, step: &HoleStep) -> StepResult<()> {
    dressup::hole(self, step)
  }

  fn draft(&mut self, step: &DraftStep) -> StepResult<()> {
    dressup::draft(self, step)
  }

  fn mirror(&mut self, step: &MirrorStep) -> StepResult<()> {
    transform::mirror(self, step)
  }

  fn pattern(&mut self, step: &PatternStep) -> StepResult<()> {
    pattern::run(self, step)
  }

  fn move_bodies(&mut self, step: &MoveStep) -> StepResult<()> {
    transform::move_bodies(self, step)
  }

  fn scale(&mut self, step: &ScaleStep) -> StepResult<()> {
    transform::scale(self, step)
  }

  fn combine(&mut self, step: &CombineStep) -> StepResult<()> {
    combine::run(self, step)
  }

  fn construction_plane(&mut self, step: &ConstructionPlaneStep) -> StepResult<()> {
    construction::plane(self, step)
  }

  fn construction_axis(&mut self, step: &ConstructionAxisStep) -> StepResult<()> {
    construction::axis(self, step)
  }

  fn imported(&mut self, step: &ImportedStep) -> StepResult<()> {
    construction::imported(self, step)
  }
}
