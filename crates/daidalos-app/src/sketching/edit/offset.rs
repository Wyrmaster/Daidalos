//! The Offset tool: click a curve and the chain of lines and arcs connected to it is offset by the distance of the
//! pointer, to the side the pointer is on (both sides are previewed, the chosen one strongly). A typed distance
//! (an expression) replaces the pointer's. `C` switches the parallel and distance constraints to the originals.

use daidalos_sketch::{EditResult, EntityId, Sketch};

use super::{PreviewCache, chain_of, curve_at, curve_item, preview_items, preview_key, report_removed};
use crate::forms::expr::ExprKind;
use crate::sketching::draw::{
  Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, mm, typed_key,
};
use crate::sketching::geom::{Pt, entity_distance};
use crate::sketching::numeric::{Field, NumericInput};
use crate::sketching::snap::Snapped;
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, OverlayItem, Stroke};

pub const ID: &str = "offset";

const FIELDS: [Field; 1] = [Field {
  label: "Distance",
  kind: ExprKind::Length,
}];

/// An offset made on a copy of the sketch: the copy and what it created.
struct Made {
  sketch: Sketch,
  result: EditResult,
  /// How near the new curves are to the pointer (which side was meant).
  near: f64,
}

pub struct Offset {
  cache: PreviewCache,
  chain: Vec<EntityId>,
  raw: Pt,
  constrain: bool,
  numeric: NumericInput,
}

impl Default for Offset {
  fn default() -> Self {
    Self {
      cache: PreviewCache::default(),
      chain: Vec::new(),
      raw: (0.0, 0.0),
      constrain: true,
      numeric: NumericInput::new(&FIELDS),
    }
  }
}

impl Offset {
  /// The distance from the chain to the pointer, or the typed one.
  fn size(&self, ctx: &Ctx) -> f64 {
    if let Some(typed) = self.numeric.value(0, ctx.document) {
      return typed.abs();
    }
    self
      .chain
      .iter()
      .map(|id| entity_distance(ctx.sketch, *id, self.raw))
      .fold(f64::INFINITY, f64::min)
  }

  fn attempt(&self, ctx: &Ctx, signed: f64) -> Option<Made> {
    let mut sketch = ctx.sketch.clone();
    let result = sketch.offset(&self.chain, signed, self.constrain).ok()?;
    let near = result
      .created_entities
      .iter()
      .map(|id| entity_distance(&sketch, *id, self.raw))
      .fold(f64::INFINITY, f64::min);
    Some(Made { sketch, result, near })
  }

  /// Both sides: the one the pointer is nearer to first.
  fn sides(&self, ctx: &Ctx) -> Vec<Made> {
    let size = self.size(ctx);
    if size < MIN_LENGTH {
      return Vec::new();
    }
    let mut made: Vec<Made> = [size, -size].into_iter().filter_map(|d| self.attempt(ctx, d)).collect();
    made.sort_by(|a, b| a.near.total_cmp(&b.near));
    made
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    if self.numeric.has_error(ctx.document) {
      return Err(Failure::new("The distance cannot be evaluated."));
    }
    if self.numeric.value(0, ctx.document).is_some_and(|typed| typed < 0.0) {
      return Err(Failure::new(
        "Type the distance as a positive number: the side is the one the pointer is on.",
      ));
    }
    let Some(chosen) = self.sides(ctx).into_iter().next() else {
      return Err(Failure::new("The offset needs a distance and has to fit the curves."));
    };
    let before = ctx.sketch.clone();
    *ctx.sketch = chosen.sketch;
    report_removed(ctx, &before, &chosen.result);
    self.reset();
    ctx.selected.clear();
    Ok(Outcome::Committed)
  }

  fn pick(&mut self, p: Pt, ctx: &mut Ctx) -> DrawResult {
    if let Some(entity) = curve_at(ctx, p) {
      self.chain = chain_of(ctx.sketch, entity);
      *ctx.selected = self.chain.clone();
    }
    Ok(Outcome::Handled)
  }

  fn key(&mut self, key: ToolKey) -> Outcome {
    if key == ToolKey::Char('c') && !self.numeric.is_typing() {
      self.constrain = !self.constrain;
      return Outcome::Handled;
    }
    typed_key(&mut self.numeric, key)
  }
}

impl Offset {
  /// Both sides of the offset as preview items: the operation runs once for each.
  fn preview(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let made = self.sides(ctx);
    let mut items = Vec::new();
    for (index, side) in made.iter().enumerate() {
      let stroke = if index == 0 { Stroke::Preview } else { Stroke::Guide };
      items.extend(preview_items(
        &side.sketch,
        &side.result.created_entities,
        ctx.frame,
        stroke,
      ));
    }
    if made.is_empty() {
      items.extend(
        self
          .chain
          .iter()
          .filter_map(|id| curve_item(ctx.sketch, ctx.frame, *id, Stroke::Hover)),
      );
    }
    items
  }

  /// Escape, right click and typing.
  fn control(&mut self, input: Input, ctx: &mut Ctx) -> Outcome {
    match input {
      Input::Back if clear_typing(&mut self.numeric) => Outcome::Handled,
      Input::Back | Input::Finish if self.is_busy() => {
        self.reset();
        ctx.selected.clear();
        Outcome::Handled
      }
      Input::Key(key) if self.is_busy() => self.key(key),
      _ => Outcome::Ignored,
    }
  }
}

impl Drawing for Offset {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    if self.chain.is_empty() {
      return "Offset: click a line, arc or circle (the connected chain is taken). Esc leaves.".into();
    }
    let state = if self.constrain { "on" } else { "off" };
    format!(
      "Offset: move the pointer to the side and click, or type the distance and press Enter. C: constraints {state}."
    )
  }

  fn is_busy(&self) -> bool {
    !self.chain.is_empty()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) => {
        self.raw = p;
        Ok(Outcome::Handled)
      }
      Input::Click(p) if self.chain.is_empty() => self.pick(p, ctx),
      Input::Click(p) => {
        self.raw = p;
        self.place(ctx)
      }
      Input::Accept if !self.chain.is_empty() => self.place(ctx),
      other => Ok(self.control(other, ctx)),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let state = (&self.chain, self.constrain, self.numeric.text(0));
    self.cache.get(preview_key(ctx, self.raw, state), || self.preview(ctx))
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    if self.chain.is_empty() {
      return None;
    }
    Some(self.numeric.boxes(&[mm(self.size(ctx))], ctx.document))
  }

  fn pointer(&self) -> Option<&Snapped> {
    None
  }

  fn reset(&mut self) {
    self.chain.clear();
    self.numeric.clear();
  }
}
