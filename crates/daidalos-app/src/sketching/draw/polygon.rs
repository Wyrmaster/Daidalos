//! The Polygon tool: centre, then a corner (inscribed) or the middle of a side (circumscribed). The sides are lines
//! with equal-length constraints around a construction circle: the corners lie on it (inscribed) or the sides touch
//! it (circumscribed). `+` and `-` change the number of sides and `i` switches between inscribed and circumscribed,
//! as long as no number is being typed; the typed number is the radius of the circle.

use std::f64::consts::{PI, TAU};

use daidalos_sketch::{Dimension, EntityId, Orientation, Position};

use super::{Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, mm, typed_key};
use crate::forms::expr::ExprKind;
use crate::sketching::geom::{Pt, angle_of, arc_points, distance, on_circle};
use crate::sketching::numeric::{Field, NumericInput};
use crate::sketching::snap::{Snapped, realize};
use crate::tools::event::ToolKey;
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const ID: &str = "polygon";
pub const MIN_SIDES: usize = 3;
pub const MAX_SIDES: usize = 60;

const FIELDS: [Field; 1] = [Field {
  label: "Radius",
  kind: ExprKind::Length,
}];

pub struct Polygon {
  sides: usize,
  inscribed: bool,
  center: Option<Snapped>,
  pointer: Option<Snapped>,
  raw: Pt,
  numeric: NumericInput,
}

impl Default for Polygon {
  fn default() -> Self {
    Self {
      sides: 6,
      inscribed: true,
      center: None,
      pointer: None,
      raw: (0.0, 0.0),
      numeric: NumericInput::new(&FIELDS),
    }
  }
}

/// The corners of a polygon and the radius of its construction circle.
pub struct Layout {
  pub corners: Vec<Pt>,
  pub circle_radius: f64,
}

/// The corners of a regular polygon around `center`. `radius` is the distance to a corner (inscribed) or to the middle
/// of a side (circumscribed); `angle` is the direction of a corner or of the middle of a side.
pub fn layout(center: Pt, radius: f64, angle: f64, sides: usize, inscribed: bool) -> Layout {
  let step = TAU / sides as f64;
  let (corner_radius, first) = if inscribed {
    (radius, angle)
  } else {
    (radius / (PI / sides as f64).cos(), angle - step / 2.0)
  };
  Layout {
    corners: (0..sides)
      .map(|index| on_circle(center, corner_radius, first + step * index as f64))
      .collect(),
    circle_radius: radius,
  }
}

/// The sides between the corners, each tied to the construction circle, all of one length.
fn add_sides(ctx: &mut Ctx, corners: &[Pt], circle: EntityId, inscribed: bool) -> Result<(), Failure> {
  let points = corners
    .iter()
    .map(|c| ctx.sketch.add_point(c.0, c.1))
    .collect::<Result<Vec<_>, _>>()?;
  let mut lines = Vec::new();
  for index in 0..points.len() {
    let line = ctx.sketch.add_line(points[index], points[(index + 1) % points.len()])?;
    lines.push(ctx.finish(line)?);
    if inscribed {
      ctx.sketch.add_constraint(Position::Coincident {
        a: points[index],
        b: circle,
      })?;
    } else {
      ctx.sketch.add_constraint(Orientation::Tangent { a: line, b: circle })?;
    }
  }
  for pair in lines.windows(2) {
    ctx
      .sketch
      .add_constraint(Orientation::Equal { a: pair[0], b: pair[1] })?;
  }
  Ok(())
}

impl Polygon {
  #[cfg(test)]
  pub fn sides(&self) -> usize {
    self.sides
  }

  #[cfg(test)]
  pub fn is_inscribed(&self) -> bool {
    self.inscribed
  }

  fn current(&self, ctx: &Ctx) -> Option<(Layout, Option<f64>)> {
    let center = self.center.as_ref()?.point;
    let pointed = ctx.snap(self.raw, Some(center)).point;
    let typed = self.numeric.value(0, ctx.document).map(f64::abs);
    let radius = typed.unwrap_or_else(|| distance(center, pointed));
    Some((
      layout(center, radius, angle_of(center, pointed), self.sides, self.inscribed),
      typed,
    ))
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    let (Some(center), Some((shape, typed))) = (self.center.clone(), self.current(ctx)) else {
      return Ok(Outcome::Ignored);
    };
    if shape.circle_radius < MIN_LENGTH {
      return Err(Failure::new("The polygon needs a radius."));
    }
    let middle = realize(ctx.sketch, &center)?;
    let circle = ctx.sketch.add_circle(middle, shape.circle_radius)?;
    ctx.sketch.set_construction(circle, true)?;
    add_sides(ctx, &shape.corners, circle, self.inscribed)?;
    if let Some(value) = typed {
      ctx.dimension(Dimension::Radius { circle, value }, (&self.numeric, 0))?;
    }
    self.reset();
    Ok(Outcome::Committed)
  }

  /// `+`, `-` and `i` while nothing is typed.
  fn option_key(&mut self, key: ToolKey) -> bool {
    match key {
      ToolKey::Char('+' | '=') if self.sides < MAX_SIDES => self.sides += 1,
      ToolKey::Char('-') if self.sides > MIN_SIDES => self.sides -= 1,
      ToolKey::Char('i' | 'I') => self.inscribed = !self.inscribed,
      _ => return false,
    }
    true
  }
}

impl Polygon {
  /// Options while nothing is typed, otherwise the numeric entry.
  fn key(&mut self, key: ToolKey) -> Outcome {
    if !self.numeric.is_typing() && self.option_key(key) {
      return Outcome::Handled;
    }
    typed_key(&mut self.numeric, key)
  }

  fn pointed(&mut self, input: Input, p: Pt, ctx: &mut Ctx) -> DrawResult {
    self.raw = p;
    if matches!(input, Input::Move(_)) {
      self.pointer = Some(ctx.snap(p, self.center.as_ref().map(|s| s.point)));
      return Ok(Outcome::Handled);
    }
    if self.center.is_none() {
      self.center = Some(ctx.snap(p, None));
      return Ok(Outcome::Handled);
    }
    self.place(ctx)
  }

  fn control(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Accept if self.center.is_some() => {
        if self.numeric.has_error(ctx.document) {
          return Err(Failure::new("The number cannot be evaluated."));
        }
        self.place(ctx)
      }
      Input::Back if clear_typing(&mut self.numeric) => Ok(Outcome::Handled),
      Input::Back | Input::Finish if self.is_busy() => {
        self.reset();
        Ok(Outcome::Handled)
      }
      Input::Key(key) => Ok(self.key(key)),
      _ => Ok(Outcome::Ignored),
    }
  }
}

impl Drawing for Polygon {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    let kind = if self.inscribed { "inscribed" } else { "circumscribed" };
    let step = if self.center.is_some() {
      "Click a corner (or type the radius)."
    } else {
      "Click the center."
    };
    format!(
      "{step} {} sides, {kind}: + and - change the sides, I switches.",
      self.sides
    )
  }

  fn is_busy(&self) -> bool {
    self.center.is_some()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) | Input::Click(p) => self.pointed(input, p, ctx),
      _ => self.control(input, ctx),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let (Some(center), Some((shape, _))) = (self.center.as_ref(), self.current(ctx)) else {
      return Vec::new();
    };
    let mut ring = shape.corners.clone();
    ring.extend(shape.corners.first().copied());
    let circle = arc_points(center.point, shape.circle_radius, 0.0, TAU);
    vec![ctx.band(&ring), ctx.band(&circle), ctx.mark(center.point)]
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    let (shape, _) = self.current(ctx)?;
    Some(self.numeric.boxes(&[mm(shape.circle_radius)], ctx.document))
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.center = None;
    self.numeric.clear();
  }
}
