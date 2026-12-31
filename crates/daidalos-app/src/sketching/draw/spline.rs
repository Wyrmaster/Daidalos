//! The Spline tool: click the points, finish with a double click, Enter or a right click. `K` switches between fit
//! points (the curve passes through them) and control points (the points are the control polygon).

use daidalos_sketch::SplineKind;

use super::{Ctx, DrawResult, Drawing, Failure, Input, Outcome};
use crate::sketching::geom::Pt;
use crate::sketching::snap::{Snapped, realize};
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const ID: &str = "spline";

pub struct Spline {
  kind: SplineKind,
  picked: Vec<Snapped>,
  pointer: Option<Snapped>,
  raw: Pt,
}

impl Default for Spline {
  fn default() -> Self {
    Self {
      kind: SplineKind::Fit,
      picked: Vec::new(),
      pointer: None,
      raw: (0.0, 0.0),
    }
  }
}

impl Spline {
  #[cfg(test)]
  pub fn kind(&self) -> SplineKind {
    self.kind
  }

  fn finish(&mut self, ctx: &mut Ctx) -> DrawResult {
    if self.picked.is_empty() {
      return Ok(Outcome::Ignored);
    }
    if self.picked.len() < 2 {
      self.reset();
      return Ok(Outcome::Handled);
    }
    let ids = self
      .picked
      .iter()
      .map(|p| realize(ctx.sketch, p))
      .collect::<Result<Vec<_>, _>>()?;
    let degree = 3.min(ids.len() - 1);
    if ids.windows(2).any(|pair| pair[0] == pair[1]) {
      return Err(Failure::new("Two neighbouring points of the spline are the same."));
    }
    let spline = ctx.sketch.add_spline(self.kind, &ids, degree)?;
    ctx.finish(spline)?;
    self.reset();
    Ok(Outcome::Committed)
  }
}

impl Spline {
  fn pointed(&mut self, input: Input, p: Pt, ctx: &mut Ctx) -> DrawResult {
    self.raw = p;
    let snapped = ctx.snap(p, self.picked.last().map(|s| s.point));
    if matches!(input, Input::Move(_)) {
      self.pointer = Some(snapped);
    } else if self.picked.last().is_none_or(|last| last.point != snapped.point) {
      self.picked.push(snapped);
    }
    Ok(Outcome::Handled)
  }
}

impl Drawing for Spline {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    let kind = if self.kind == SplineKind::Fit { "fit" } else { "control" };
    format!("Click the {kind} points. Double click or Enter ends the spline; K switches fit and control points.")
  }

  fn is_busy(&self) -> bool {
    !self.picked.is_empty()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) | Input::Click(p) => self.pointed(input, p, ctx),
      Input::DoubleClick(_) | Input::Finish | Input::Accept => self.finish(ctx),
      Input::Back if self.is_busy() => {
        self.reset();
        Ok(Outcome::Handled)
      }
      Input::Key(ToolKey::Char('k' | 'K')) => {
        self.kind = if self.kind == SplineKind::Fit {
          SplineKind::Control
        } else {
          SplineKind::Fit
        };
        Ok(Outcome::Handled)
      }
      _ => Ok(Outcome::Ignored),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    if self.picked.is_empty() {
      return Vec::new();
    }
    let mut points: Vec<Pt> = self.picked.iter().map(|p| p.point).collect();
    points.push(ctx.snap(self.raw, points.last().copied()).point);
    let mut items = vec![ctx.band(&points)];
    items.extend(self.picked.iter().map(|p| ctx.mark(p.point)));
    items
  }

  fn readout(&self, _: &Ctx) -> Option<Vec<FieldBox>> {
    None
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.picked.clear();
  }
}
