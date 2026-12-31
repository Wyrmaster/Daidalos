//! The Arc tools: three points (start, end, a point on the arc) or centre, start and end. Arcs run counter-clockwise
//! from start to end; the three-point arc swaps its ends when the picks go clockwise. A typed radius becomes a
//! dimension.

use daidalos_sketch::{Dimension, EntityId, Position};

use super::{Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, degrees, mm, typed_key};
use crate::forms::expr::ExprKind;
use crate::sketching::geom::{Pt, angle_of, arc_points, ccw_sweep, circumcircle, distance, on_circle};
use crate::sketching::numeric::{Field, NumericInput};
use crate::sketching::snap::{Snapped, Target, realize};
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const THREE_ID: &str = "arc-3p";
pub const CENTER_ID: &str = "arc-center";

const FIELDS: [Field; 2] = [
  Field {
    label: "Radius",
    kind: ExprKind::Length,
  },
  Field {
    label: "Sweep",
    kind: ExprKind::Angle,
  },
];

/// An arc as it would be made now.
struct Shape {
  center: Pt,
  radius: f64,
  start_angle: f64,
  sweep: f64,
  /// The 3-point arc picked its ends clockwise: they are swapped.
  swapped: bool,
  typed_radius: Option<f64>,
}

pub struct Arc {
  center_mode: bool,
  picked: Vec<Snapped>,
  pointer: Option<Snapped>,
  raw: Pt,
  numeric: NumericInput,
}

impl Arc {
  pub fn new(center_mode: bool) -> Self {
    Self {
      center_mode,
      picked: Vec::new(),
      pointer: None,
      raw: (0.0, 0.0),
      numeric: NumericInput::new(&FIELDS),
    }
  }

  fn pointed(&self, ctx: &Ctx) -> Pt {
    ctx.snap(self.raw, self.picked.first().map(|s| s.point)).point
  }

  fn center_shape(&self, ctx: &Ctx) -> Option<Shape> {
    let center = self.picked.first()?.point;
    let pointed = self.pointed(ctx);
    let typed_radius = self.numeric.value(0, ctx.document).map(f64::abs);
    let (radius, start_angle) = match self.picked.get(1) {
      Some(start) => (distance(center, start.point), angle_of(center, start.point)),
      None => (typed_radius?, angle_of(center, pointed)),
    };
    let radius = typed_radius.unwrap_or(radius);
    let sweep = match self.picked.get(1) {
      Some(_) => self
        .numeric
        .value(1, ctx.document)
        .unwrap_or_else(|| ccw_sweep(start_angle, angle_of(center, pointed))),
      None => return None,
    };
    Some(Shape {
      center,
      radius,
      start_angle,
      sweep,
      swapped: false,
      typed_radius,
    })
  }

  fn three_shape(&self, ctx: &Ctx) -> Option<Shape> {
    let (start, end) = (self.picked.first()?.point, self.picked.get(1)?.point);
    let (center, radius) = circumcircle(start, end, self.pointed(ctx))?;
    let (a_s, a_m, a_e) = (
      angle_of(center, start),
      angle_of(center, self.pointed(ctx)),
      angle_of(center, end),
    );
    let counter_clockwise = ccw_sweep(a_s, a_m) < ccw_sweep(a_s, a_e);
    let (start_angle, sweep) = if counter_clockwise {
      (a_s, ccw_sweep(a_s, a_e))
    } else {
      (a_e, ccw_sweep(a_e, a_s))
    };
    Some(Shape {
      center,
      radius,
      start_angle,
      sweep,
      swapped: !counter_clockwise,
      typed_radius: None,
    })
  }

  fn shape(&self, ctx: &Ctx) -> Option<Shape> {
    if self.center_mode {
      self.center_shape(ctx)
    } else {
      self.three_shape(ctx)
    }
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    let Some(mut shape) = self.shape(ctx) else {
      return Err(Failure::new("The three points are on one line."));
    };
    if shape.sweep < 0.0 {
      shape.start_angle += shape.sweep;
      shape.sweep = -shape.sweep;
    }
    if shape.radius < MIN_LENGTH || shape.sweep < 1e-6 {
      return Err(Failure::new("The arc needs a radius and an angle."));
    }
    let (center, start, end) = self.points(ctx, &shape)?;
    let arc = ctx.sketch.add_arc(center, start, end)?;
    ctx.finish(arc)?;
    if let Some(value) = shape.typed_radius {
      ctx.dimension(Dimension::Radius { circle: arc, value }, (&self.numeric, 0))?;
    }
    self.bind_last(ctx, arc, end, &shape)?;
    self.reset();
    Ok(Outcome::Committed)
  }

  /// The constraints that bind the last pick (the end of a centre arc, a point of a 3-point arc) to what it snapped to.
  fn last_constraints(&self, last: &Snapped, arc: EntityId, end: EntityId) -> Vec<Position> {
    match (&last.target, self.center_mode) {
      (Target::Point(point), true) => vec![Position::Coincident { a: end, b: *point }],
      (Target::Point(point), false) => vec![Position::Coincident { a: *point, b: arc }],
      (Target::OnCurve(curves), true) => curves
        .iter()
        .map(|curve| Position::Coincident { a: end, b: *curve })
        .collect(),
      _ => Vec::new(),
    }
  }

  /// The last pick lands on a point or curve: it is bound to it, when it is on the circle (not for a typed sweep).
  fn bind_last(&self, ctx: &mut Ctx, arc: EntityId, end: EntityId, shape: &Shape) -> Result<(), Failure> {
    let Some(last) = self.picked.get(2) else {
      return Ok(());
    };
    let on_circle = (distance(shape.center, last.point) - shape.radius).abs() <= ctx.tolerance;
    let typed_sweep = self.center_mode && self.numeric.value(1, ctx.document).is_some();
    if !on_circle || typed_sweep {
      return Ok(());
    }
    for constraint in self.last_constraints(last, arc, end) {
      ctx.sketch.add_constraint(constraint)?;
    }
    Ok(())
  }

  /// The centre, start and end points of a centre arc: the start is the picked point when it is that.
  fn center_points(&self, ctx: &mut Ctx, shape: &Shape) -> Result<(EntityId, EntityId, EntityId), Failure> {
    let center = realize(ctx.sketch, &self.picked[0])?;
    let start = on_circle(shape.center, shape.radius, shape.start_angle);
    let end = on_circle(shape.center, shape.radius, shape.start_angle + shape.sweep);
    let start_id = match self.picked.get(1) {
      Some(picked) if distance(picked.point, start) < 1e-9 => realize(ctx.sketch, picked)?,
      _ => ctx.sketch.add_point(start.0, start.1)?,
    };
    Ok((center, start_id, ctx.sketch.add_point(end.0, end.1)?))
  }

  fn points(&self, ctx: &mut Ctx, shape: &Shape) -> Result<(EntityId, EntityId, EntityId), Failure> {
    if self.center_mode {
      return self.center_points(ctx, shape);
    }
    let center = ctx.sketch.add_point(shape.center.0, shape.center.1)?;
    let first = realize(ctx.sketch, &self.picked[0])?;
    let second = realize(ctx.sketch, &self.picked[1])?;
    Ok(if shape.swapped {
      (center, second, first)
    } else {
      (center, first, second)
    })
  }

  fn needed(&self) -> usize {
    3
  }
}

impl Arc {
  fn takes_numbers(&self) -> bool {
    self.center_mode && self.is_busy()
  }

  fn typing(&self) -> bool {
    self.center_mode && self.numeric.is_typing()
  }

  fn pointer_input(&mut self, input: Input, p: Pt, ctx: &mut Ctx) -> DrawResult {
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
    if self.picked.len() == 2 {
      self.numeric.focus(1);
    }
    Ok(Outcome::Handled)
  }

  fn control(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Accept if self.typing() => self.accept_typed(ctx),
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

impl Drawing for Arc {
  fn id(&self) -> &'static str {
    if self.center_mode { CENTER_ID } else { THREE_ID }
  }

  fn hint(&self) -> String {
    match (self.center_mode, self.picked.len()) {
      (true, 0) => "Click the center of the arc.".into(),
      (true, 1) => "Click the start of the arc, or type the radius.".into(),
      (true, _) => "Click the end of the arc, or type the sweep angle.".into(),
      (false, 0) => "Click the start of the arc.".into(),
      (false, 1) => "Click the end of the arc.".into(),
      (false, _) => "Click a point on the arc.".into(),
    }
  }

  fn is_busy(&self) -> bool {
    !self.picked.is_empty()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) | Input::Click(p) => self.pointer_input(input, p, ctx),
      _ => self.control(input, ctx),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let mut items: Vec<OverlayItem> = self.picked.iter().map(|p| ctx.mark(p.point)).collect();
    if let Some(shape) = self.shape(ctx) {
      items.push(ctx.band(&arc_points(shape.center, shape.radius, shape.start_angle, shape.sweep)));
    } else if let Some(first) = self.picked.first() {
      items.push(ctx.band(&[first.point, self.pointed(ctx)]));
    }
    items
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    if !self.center_mode || self.picked.is_empty() {
      return None;
    }
    let center = self.picked[0].point;
    let live_radius = distance(center, self.pointed(ctx));
    let live_sweep = self.shape(ctx).map_or(0.0, |shape| shape.sweep);
    Some(
      self
        .numeric
        .boxes(&[mm(live_radius), degrees(live_sweep)], ctx.document),
    )
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.picked.clear();
    self.numeric.clear();
  }
}

impl Arc {
  /// Enter with typed numbers: the typed radius sets the start (stage 1), the typed sweep or the pointer the end.
  fn accept_typed(&mut self, ctx: &mut Ctx) -> DrawResult {
    if self.numeric.has_error(ctx.document) {
      return Err(Failure::new("The number cannot be evaluated."));
    }
    if self.picked.len() == 1 {
      let center = self.picked[0].point;
      let Some(radius) = self.numeric.value(0, ctx.document) else {
        return Ok(Outcome::Handled);
      };
      let start = on_circle(center, radius.abs(), angle_of(center, self.pointed(ctx)));
      self.picked.push(Snapped::free(start));
      self.numeric.focus(1);
      return Ok(Outcome::Handled);
    }
    if self.picked.len() == 2 {
      self.picked.push(Snapped::free(self.pointed(ctx)));
      return self.place(ctx);
    }
    Ok(Outcome::Handled)
  }
}
