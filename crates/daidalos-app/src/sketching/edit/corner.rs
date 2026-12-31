//! The Fillet and Chamfer tools: click the corner where two lines meet (or pick the two lines one after the other), then
//! move the pointer or type the radius or distance (an expression) and click or press Enter. The result is previewed.
//! `C` switches the tangent constraints of a fillet.

use daidalos_sketch::{EditResult, EntityId, EntityKind, Sketch, SketchResult};

use super::{PreviewCache, preview_items, preview_key, report_removed};
use crate::forms::expr::ExprKind;
use crate::sketching::draw::{
  Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, mm, typed_key,
};
use crate::sketching::geom::{Pt, distance};
use crate::sketching::numeric::{Field, NumericInput};
use crate::sketching::pick::nearest_of;
use crate::sketching::snap::Snapped;
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, OverlayItem, Stroke};

pub const FILLET_ID: &str = "fillet";
pub const CHAMFER_ID: &str = "chamfer";

const RADIUS: [Field; 1] = [Field {
  label: "Radius",
  kind: ExprKind::Length,
}];
const DISTANCE: [Field; 1] = [Field {
  label: "Distance",
  kind: ExprKind::Length,
}];

pub struct Corner {
  cache: PreviewCache,
  chamfer: bool,
  /// The two lines, once picked.
  lines: Vec<EntityId>,
  raw: Pt,
  constrain: bool,
  numeric: NumericInput,
}

fn is_line(sketch: &Sketch, id: EntityId) -> bool {
  sketch
    .entity(id)
    .is_ok_and(|entity| matches!(entity.kind, EntityKind::Line { .. }))
}

/// The two lines that end in the point, when exactly two do.
fn lines_at(sketch: &Sketch, point: EntityId) -> Option<[EntityId; 2]> {
  let found: Vec<EntityId> = sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Line { a, b } if a == point || b == point))
    .map(|(id, _)| id)
    .collect();
  match found[..] {
    [first, second] => Some([first, second]),
    _ => None,
  }
}

impl Corner {
  pub fn new(chamfer: bool) -> Self {
    Self {
      cache: PreviewCache::default(),
      chamfer,
      lines: Vec::new(),
      raw: (0.0, 0.0),
      constrain: true,
      numeric: NumericInput::new(if chamfer { &DISTANCE } else { &RADIUS }),
    }
  }

  /// The corner point of the picked lines (their shared end point).
  fn corner(&self, sketch: &Sketch) -> Option<Pt> {
    let [first, second] = self.lines[..] else {
      return None;
    };
    let ends = |id| match sketch.entity(id).ok()?.kind {
      EntityKind::Line { a, b } => Some([a, b]),
      _ => None,
    };
    let shared = ends(first)?
      .into_iter()
      .find(|point| ends(second).is_some_and(|other| other.contains(point)))?;
    sketch.point(shared).ok()
  }

  /// The radius or distance: typed, or how far the pointer is from the corner.
  fn size(&self, ctx: &Ctx) -> f64 {
    if let Some(typed) = self.numeric.value(0, ctx.document) {
      return typed.abs();
    }
    self.corner(ctx.sketch).map_or(0.0, |corner| distance(corner, self.raw))
  }

  fn apply(&self, sketch: &mut Sketch, size: f64) -> SketchResult<EditResult> {
    let [first, second] = self.lines[..] else {
      return Ok(EditResult::default());
    };
    if self.chamfer {
      sketch.chamfer(first, second, size, size)
    } else {
      sketch.fillet(first, second, size, self.constrain)
    }
  }

  fn pick(&mut self, p: Pt, ctx: &Ctx) -> Result<(), Failure> {
    if let Some(point) = nearest_of(ctx.sketch, p, ctx.tolerance, true)
      && let Some(pair) = lines_at(ctx.sketch, point)
    {
      self.lines = pair.to_vec();
      return Ok(());
    }
    let Some(hit) = nearest_of(ctx.sketch, p, ctx.tolerance, false).filter(|id| is_line(ctx.sketch, *id)) else {
      return Err(Failure::new("Click the corner of two lines, or pick a line."));
    };
    if !self.lines.contains(&hit) {
      self.lines.push(hit);
    }
    if self.lines.len() == 2 && self.corner(ctx.sketch).is_none() {
      self.lines.truncate(1);
      return Err(Failure::new("These lines do not meet at a corner."));
    }
    Ok(())
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    if self.numeric.has_error(ctx.document) {
      return Err(Failure::new("The value cannot be evaluated."));
    }
    let size = self.size(ctx);
    if size < MIN_LENGTH {
      return Err(Failure::new("Move the pointer away from the corner or type a size."));
    }
    let before = ctx.sketch.clone();
    let mut after = ctx.sketch.clone();
    let result = self.apply(&mut after, size).map_err(Failure::from)?;
    *ctx.sketch = after;
    report_removed(ctx, &before, &result);
    self.reset();
    Ok(Outcome::Committed)
  }
}

impl Corner {
  /// The rounded or cut corner as preview items.
  fn preview(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let mut after = ctx.sketch.clone();
    match self.apply(&mut after, self.size(ctx)) {
      Ok(result) => {
        let mut shown = result.created_entities.clone();
        shown.extend(self.lines.iter().copied());
        preview_items(&after, &shown, ctx.frame, Stroke::Preview)
      }
      Err(_) => Vec::new(),
    }
  }

  /// A click: the first two pick the lines, the next one places the corner.
  fn click(&mut self, p: Pt, ctx: &mut Ctx) -> DrawResult {
    self.raw = p;
    if self.lines.len() < 2 {
      self.pick(p, ctx)?;
      return Ok(Outcome::Handled);
    }
    self.place(ctx)
  }

  /// Escape, right click, the constraint switch and typing.
  fn control(&mut self, input: Input) -> Outcome {
    match input {
      Input::Back if clear_typing(&mut self.numeric) => Outcome::Handled,
      Input::Back | Input::Finish if self.is_busy() => {
        self.reset();
        Outcome::Handled
      }
      Input::Key(ToolKey::Char('c')) if !self.numeric.is_typing() && !self.chamfer => {
        self.constrain = !self.constrain;
        Outcome::Handled
      }
      Input::Key(key) if self.lines.len() == 2 => typed_key(&mut self.numeric, key),
      _ => Outcome::Ignored,
    }
  }
}

impl Drawing for Corner {
  fn id(&self) -> &'static str {
    if self.chamfer { CHAMFER_ID } else { FILLET_ID }
  }

  fn hint(&self) -> String {
    let (what, size) = if self.chamfer {
      ("Chamfer", "distance")
    } else {
      ("Fillet", "radius")
    };
    match self.lines.len() {
      0 => format!("{what}: click the corner of two lines, or pick the first line. Esc leaves."),
      1 => format!("{what}: pick the second line."),
      _ => format!("{what}: move the pointer or type the {size}, then click or press Enter."),
    }
  }

  fn is_busy(&self) -> bool {
    !self.lines.is_empty()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) => {
        self.raw = p;
        Ok(Outcome::Handled)
      }
      Input::Click(p) => self.click(p, ctx),
      Input::Accept if self.lines.len() == 2 => self.place(ctx),
      other => Ok(self.control(other)),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    if self.lines.len() < 2 {
      return Vec::new();
    }
    let state = (&self.lines, self.chamfer, self.constrain, self.numeric.text(0));
    self.cache.get(preview_key(ctx, self.raw, state), || self.preview(ctx))
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    (self.lines.len() == 2).then(|| self.numeric.boxes(&[mm(self.size(ctx))], ctx.document))
  }

  fn pointer(&self) -> Option<&Snapped> {
    None
  }

  fn reset(&mut self) {
    self.lines.clear();
    self.numeric.clear();
  }
}
