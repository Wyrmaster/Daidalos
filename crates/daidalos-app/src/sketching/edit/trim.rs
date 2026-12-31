//! The Trim tool: click the part of a line, arc or circle that lies between the cuts of other curves and it goes. The
//! part that would go is drawn in red under the pointer.

use daidalos_sketch::EntityId;

use super::{curve_at, report_removed};
use crate::sketching::draw::{Ctx, DrawResult, Drawing, Failure, Input, Outcome};
use crate::sketching::geom::Pt;
use crate::sketching::snap::Snapped;
use crate::tools::overlay::{FieldBox, OverlayItem, Stroke};

pub const ID: &str = "trim";

#[derive(Default)]
pub struct Trim {
  raw: Pt,
  hover: Option<EntityId>,
}

impl Trim {
  fn click(&mut self, p: Pt, ctx: &mut Ctx) -> DrawResult {
    let Some(entity) = curve_at(ctx, p) else {
      return Ok(Outcome::Handled);
    };
    let before = ctx.sketch.clone();
    let result = ctx.sketch.trim(entity, p).map_err(Failure::from)?;
    report_removed(ctx, &before, &result);
    self.hover = None;
    Ok(Outcome::Committed)
  }
}

impl Drawing for Trim {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    "Trim: click the part of a line, arc or circle to remove (it is shown in red). Esc leaves.".into()
  }

  fn is_busy(&self) -> bool {
    false
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) => {
        (self.raw, self.hover) = (p, curve_at(ctx, p));
        Ok(Outcome::Handled)
      }
      Input::Click(p) => self.click(p, ctx),
      _ => Ok(Outcome::Ignored),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let Some(entity) = self.hover else {
      return Vec::new();
    };
    let Ok(points) = ctx.sketch.trim_preview(entity, self.raw) else {
      return Vec::new();
    };
    vec![OverlayItem::Curve {
      frame: ctx.frame,
      points,
      stroke: Stroke::Removal,
    }]
  }

  fn readout(&self, _: &Ctx) -> Option<Vec<FieldBox>> {
    None
  }

  fn pointer(&self) -> Option<&Snapped> {
    None
  }

  fn reset(&mut self) {
    self.hover = None;
  }
}
