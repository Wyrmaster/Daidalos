//! The Circle tools: centre and radius, or three points on the circle. A typed radius becomes a dimension; picked
//! points that were existing points of the sketch end up on the circle with coincident constraints.

use daidalos_sketch::{Dimension, EntityId, Position};

use super::{Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, mm, typed_key};
use crate::forms::expr::ExprKind;
use crate::sketching::geom::{Pt, circumcircle, distance};
use crate::sketching::numeric::{Field, NumericInput};
use crate::sketching::snap::{Snapped, Target, realize};
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const ID: &str = "circle";
pub const THREE_ID: &str = "circle-3p";

const FIELDS: [Field; 2] = [
  Field {
    label: "Radius",
    kind: ExprKind::Length,
  },
  Field {
    label: "Diameter",
    kind: ExprKind::Length,
  },
];

pub struct Circle {
  three: bool,
  picked: Vec<Snapped>,
  pointer: Option<Snapped>,
  raw: Pt,
  numeric: NumericInput,
}

impl Circle {
  pub fn new(three: bool) -> Self {
    Self {
      three,
      picked: Vec::new(),
      pointer: None,
      raw: (0.0, 0.0),
      numeric: NumericInput::linked(&FIELDS, 2.0),
    }
  }

  /// Centre, radius and the typed radius for the pointer.
  fn shape(&self, ctx: &Ctx) -> Option<(Pt, f64, Option<f64>)> {
    let first = self.picked.first()?.point;
    let pointed = ctx.snap(self.raw, Some(first)).point;
    if self.three {
      let third = if self.picked.len() >= 2 { pointed } else { return None };
      let (center, radius) = circumcircle(first, self.picked[1].point, third)?;
      return Some((center, radius, None));
    }
    let typed = self.numeric.value(0, ctx.document).map(f64::abs);
    Some((first, typed.unwrap_or_else(|| distance(first, pointed)), typed))
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    let Some((center, radius, typed)) = self.shape(ctx) else {
      return Err(Failure::new("The three points are on one line."));
    };
    if radius < MIN_LENGTH {
      return Err(Failure::new("The circle needs a radius."));
    }
    let center_point = if self.three {
      ctx.sketch.add_point(center.0, center.1)?
    } else {
      realize(ctx.sketch, &self.picked[0])?
    };
    let circle = ctx.sketch.add_circle(center_point, radius)?;
    ctx.finish(circle)?;
    if self.three {
      self.bind_picked(ctx, circle)?;
    }
    self.dimension_for(ctx, circle, typed)?;
    self.reset();
    Ok(Outcome::Committed)
  }

  /// The typed size becomes a dimension: a diameter when the diameter box was typed, else a radius.
  fn dimension_for(&self, ctx: &mut Ctx, circle: EntityId, typed: Option<f64>) -> Result<(), Failure> {
    let Some(value) = typed else {
      return Ok(());
    };
    if self.numeric.source() == Some(1) {
      let dimension = Dimension::Diameter {
        circle,
        value: value * 2.0,
      };
      return ctx.dimension(dimension, (&self.numeric, 1));
    }
    ctx.dimension(Dimension::Radius { circle, value }, (&self.numeric, 0))
  }

  fn bind_picked(&self, ctx: &mut Ctx, circle: EntityId) -> Result<(), Failure> {
    for picked in &self.picked {
      if let Target::Point(point) = picked.target {
        ctx
          .sketch
          .add_constraint(Position::Coincident { a: point, b: circle })?;
      }
    }
    Ok(())
  }

  fn needed(&self) -> usize {
    if self.three { 3 } else { 2 }
  }
}

impl Circle {
  /// Whether typed numbers go somewhere (a radius after the centre).
  fn takes_numbers(&self) -> bool {
    !self.three && !self.picked.is_empty()
  }

  fn pointed(&mut self, input: Input, p: Pt, ctx: &mut Ctx) -> DrawResult {
    self.raw = p;
    let snapped = ctx.snap(p, self.picked.first().map(|s| s.point));
    if matches!(input, Input::Move(_)) {
      self.pointer = Some(snapped);
      return Ok(Outcome::Handled);
    }
    self.picked.push(snapped);
    if self.picked.len() == self.needed() {
      return self.place(ctx);
    }
    Ok(Outcome::Handled)
  }

  fn control(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Accept if self.takes_numbers() => {
        if self.numeric.has_error(ctx.document) {
          return Err(Failure::new(self.numeric.first_error(ctx.document).unwrap_or_default()));
        }
        self.place(ctx)
      }
      Input::Back if clear_typing(&mut self.numeric) => Ok(Outcome::Handled),
      Input::Back | Input::Finish if self.is_busy() => {
        self.reset();
        Ok(Outcome::Handled)
      }
      Input::Key(key) if self.takes_numbers() => Ok(typed_key(&mut self.numeric, key)),
      _ => Ok(Outcome::Ignored),
    }
  }
}

impl Drawing for Circle {
  fn id(&self) -> &'static str {
    if self.three { THREE_ID } else { ID }
  }

  fn hint(&self) -> String {
    match (self.three, self.picked.len()) {
      (false, 0) => "Click the center of the circle.".into(),
      (false, _) => "Click to set the radius, or type it.".into(),
      (true, 0) => "Click the first point on the circle.".into(),
      (true, 1) => "Click the second point on the circle.".into(),
      (true, _) => "Click the third point on the circle.".into(),
    }
  }

  fn is_busy(&self) -> bool {
    !self.picked.is_empty()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) | Input::Click(p) => self.pointed(input, p, ctx),
      _ => self.control(input, ctx),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let mut items: Vec<OverlayItem> = self.picked.iter().map(|p| ctx.mark(p.point)).collect();
    if let Some((center, radius, _)) = self.shape(ctx) {
      let ring = crate::sketching::geom::arc_points(center, radius, 0.0, std::f64::consts::TAU);
      items.push(ctx.band(&ring));
    }
    items
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    if self.three {
      return None;
    }
    let (_, radius, _) = self.shape(ctx)?;
    Some(self.numeric.boxes(&[mm(radius), mm(radius * 2.0)], ctx.document))
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.picked.clear();
    self.numeric.clear();
  }
}
