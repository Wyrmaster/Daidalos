//! The Point tool: every click makes a point (on a curve or at the middle of a line when it snapped there).

use super::{Ctx, DrawResult, Drawing, Input, Outcome};
use crate::sketching::snap::{Snapped, Target, realize};
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const ID: &str = "point";

#[derive(Default)]
pub struct PointTool {
  pointer: Option<Snapped>,
}

impl Drawing for PointTool {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    "Click to place a point.".into()
  }

  fn is_busy(&self) -> bool {
    false
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) => {
        self.pointer = Some(ctx.snap(p, None));
        Ok(Outcome::Handled)
      }
      Input::Click(p) => {
        let snapped = ctx.snap(p, None);
        if matches!(snapped.target, Target::Point(_)) {
          return Ok(Outcome::Handled);
        }
        let point = realize(ctx.sketch, &snapped)?;
        ctx.finish(point)?;
        Ok(Outcome::Committed)
      }
      _ => Ok(Outcome::Ignored),
    }
  }

  fn overlay(&self, _: &Ctx) -> Vec<OverlayItem> {
    Vec::new()
  }

  fn readout(&self, _: &Ctx) -> Option<Vec<FieldBox>> {
    None
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {}
}
