//! The Mirror tool: select the entities (click them, or select them before choosing the tool), press Enter, then click the
//! line to mirror about. The copies are previewed under the pointer. `C` switches the symmetric and equal constraints to
//! the originals.

use daidalos_sketch::{EntityId, EntityKind};

use super::{PreviewCache, curve_at, preview_items, preview_key, report_removed};
use crate::sketching::draw::{Ctx, DrawResult, Drawing, Failure, Input, Outcome};
use crate::sketching::geom::Pt;
use crate::sketching::snap::Snapped;
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, OverlayItem, Stroke};

pub const ID: &str = "mirror";

/// What the tool waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
  /// Entities to mirror (the selection grows with every click).
  Entities,
  /// The line to mirror about.
  Axis,
}

pub struct Mirror {
  cache: PreviewCache,
  /// `None` until the first input: a selection that exists then goes straight to the axis.
  phase: Option<Phase>,
  raw: Pt,
  constrain: bool,
}

impl Default for Mirror {
  fn default() -> Self {
    Self {
      cache: PreviewCache::default(),
      phase: None,
      raw: (0.0, 0.0),
      constrain: true,
    }
  }
}

fn is_line(ctx: &Ctx, id: EntityId) -> bool {
  ctx
    .sketch
    .entity(id)
    .is_ok_and(|entity| matches!(entity.kind, EntityKind::Line { .. }))
}

impl Mirror {
  /// The copies the click would make, as preview items.
  fn preview(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let Some(axis) = curve_at(ctx, self.raw).filter(|id| is_line(ctx, *id)) else {
      return Vec::new();
    };
    let mut after = ctx.sketch.clone();
    match after.mirror(ctx.selected, axis, self.constrain) {
      Ok(result) => preview_items(&after, &result.created_entities, ctx.frame, Stroke::Preview),
      Err(_) => Vec::new(),
    }
  }

  fn phase(&mut self, ctx: &Ctx) -> Phase {
    *self.phase.get_or_insert(if ctx.selected.is_empty() {
      Phase::Entities
    } else {
      Phase::Axis
    })
  }

  fn toggle(ctx: &mut Ctx, id: EntityId) {
    match ctx.selected.iter().position(|known| *known == id) {
      Some(index) => {
        ctx.selected.remove(index);
      }
      None => ctx.selected.push(id),
    }
  }

  fn click(&mut self, p: Pt, ctx: &mut Ctx) -> DrawResult {
    let Some(hit) = curve_at(ctx, p) else {
      return Ok(Outcome::Handled);
    };
    if self.phase(ctx) == Phase::Entities {
      Self::toggle(ctx, hit);
      return Ok(Outcome::Handled);
    }
    if !is_line(ctx, hit) {
      return Err(Failure::new("Mirror about a line: click a line."));
    }
    let before = ctx.sketch.clone();
    let entities = ctx.selected.clone();
    let result = ctx
      .sketch
      .mirror(&entities, hit, self.constrain)
      .map_err(Failure::from)?;
    report_removed(ctx, &before, &result);
    ctx.selected.clear();
    self.phase = None;
    Ok(Outcome::Committed)
  }

  fn accept(&mut self, ctx: &Ctx) -> DrawResult {
    if self.phase(ctx) == Phase::Entities && !ctx.selected.is_empty() {
      self.phase = Some(Phase::Axis);
      return Ok(Outcome::Handled);
    }
    Ok(Outcome::Ignored)
  }

  fn back(&mut self, ctx: &mut Ctx) -> Outcome {
    match (self.phase(ctx), ctx.selected.is_empty()) {
      (Phase::Axis, _) => {
        self.phase = Some(Phase::Entities);
        Outcome::Handled
      }
      (Phase::Entities, false) => {
        ctx.selected.clear();
        Outcome::Handled
      }
      (Phase::Entities, true) => Outcome::Ignored,
    }
  }
}

impl Drawing for Mirror {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    match self.phase {
      Some(Phase::Axis) => {
        let state = if self.constrain { "on" } else { "off" };
        format!("Mirror: click the line to mirror about. C: constraints {state}. Esc goes back.")
      }
      _ => "Mirror: click the entities to mirror, then press Enter. Esc leaves.".into(),
    }
  }

  fn is_busy(&self) -> bool {
    self.phase.is_some()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) => {
        self.raw = p;
        self.phase(ctx);
        Ok(Outcome::Handled)
      }
      Input::Click(p) => self.click(p, ctx),
      Input::Accept | Input::Finish => self.accept(ctx),
      Input::Back => Ok(self.back(ctx)),
      Input::Key(ToolKey::Char('c')) => {
        self.constrain = !self.constrain;
        Ok(Outcome::Handled)
      }
      _ => Ok(Outcome::Ignored),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    if self.phase != Some(Phase::Axis) {
      return Vec::new();
    }
    let state = (ctx.selected.clone(), self.constrain);
    self.cache.get(preview_key(ctx, self.raw, state), || self.preview(ctx))
  }

  fn readout(&self, _: &Ctx) -> Option<Vec<FieldBox>> {
    None
  }

  fn pointer(&self) -> Option<&Snapped> {
    None
  }

  fn reset(&mut self) {
    self.phase = None;
  }
}
