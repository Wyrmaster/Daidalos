//! The Extend tool: click a line or arc near the end that should grow and it runs on to the next curve it meets
//! (the meeting point has to be on that curve itself). The result is drawn as a preview under the pointer.

use daidalos_sketch::{EntityId, SketchError};

use super::{PreviewCache, curve_at, curve_item, preview_key, report_removed};
use crate::sketching::draw::{Ctx, DrawResult, Drawing, Failure, Input, Outcome};
use crate::sketching::geom::Pt;
use crate::sketching::snap::Snapped;
use crate::tools::overlay::{FieldBox, OverlayItem, Stroke};

pub const ID: &str = "extend";

#[derive(Default)]
pub struct Extend {
  raw: Pt,
  hover: Option<EntityId>,
  cache: PreviewCache,
}

/// The message for a line that would run into nothing.
fn nothing_to_extend_to() -> Failure {
  Failure::new("There is nothing to extend it to: the line or arc does not meet another curve when continued.")
}

impl Extend {
  fn click(&mut self, p: Pt, ctx: &mut Ctx) -> DrawResult {
    let Some(entity) = curve_at(ctx, p) else {
      return Ok(Outcome::Handled);
    };
    let before = ctx.sketch.clone();
    let result = match ctx.sketch.extend(entity, p) {
      Ok(result) => result,
      Err(SketchError::NothingToExtendTo(_)) => return Err(nothing_to_extend_to()),
      Err(error) => return Err(error.into()),
    };
    report_removed(ctx, &before, &result);
    self.hover = None;
    Ok(Outcome::Committed)
  }
}

impl Drawing for Extend {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    "Extend: click a line or arc near the end that should grow. Esc leaves.".into()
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
    self.cache.get(preview_key(ctx, self.raw, entity), || {
      let mut after = ctx.sketch.clone();
      if after.extend(entity, self.raw).is_err() {
        return Vec::new();
      }
      curve_item(&after, ctx.frame, entity, Stroke::Preview)
        .into_iter()
        .collect()
    })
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
