//! The Rectangle tools: two opposite corners, or the centre and one corner. Four lines that share their corner points,
//! horizontal and vertical constraints on the sides; typed width and height become dimensions. The centre rectangle
//! also gets a construction diagonal with the centre point at its middle.

use daidalos_sketch::{Dimension, EntityId, Orientation, Position};

use super::{Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, mm, typed_key};
use crate::forms::expr::ExprKind;
use crate::sketching::geom::{Pt, distance};
use crate::sketching::numeric::{Field, NumericInput, Rule};
use crate::sketching::snap::{Snapped, realize};
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const ID: &str = "rectangle";
pub const CENTER_ID: &str = "rectangle-center";

const FIELDS: [Field; 2] = [
  Field {
    label: "Width",
    kind: ExprKind::Length,
  },
  Field {
    label: "Height",
    kind: ExprKind::Length,
  },
];

pub struct Rectangle {
  centered: bool,
  first: Option<Snapped>,
  pointer: Option<Snapped>,
  raw: Pt,
  numeric: NumericInput,
}

/// The rectangle for the pointer: lower-left and upper-right corners, and the typed sizes.
struct Box2 {
  min: Pt,
  max: Pt,
  typed: (Option<f64>, Option<f64>),
  /// The corner opposite the first one, with what it snapped to (a typed size makes it free).
  far: Snapped,
}

impl Box2 {
  fn corners(&self) -> [Pt; 4] {
    [self.min, (self.max.0, self.min.1), self.max, (self.min.0, self.max.1)]
  }

  /// The index of the corner that is `point` (the one that was clicked first).
  fn corner_at(&self, point: Pt) -> usize {
    let corners = self.corners();
    (0..4)
      .min_by(|a, b| distance(corners[*a], point).total_cmp(&distance(corners[*b], point)))
      .unwrap_or(0)
  }
}

/// Four corner points, four lines between them, horizontal and vertical constraints on the sides.
fn add_sides(
  ctx: &mut Ctx,
  rect: &Box2,
  bound: [Option<EntityId>; 4],
) -> Result<(Vec<EntityId>, Vec<EntityId>), Failure> {
  let corners = rect.corners();
  let mut ids = Vec::new();
  for (corner, known) in corners.iter().zip(bound) {
    ids.push(match known {
      Some(id) => id,
      None => ctx.sketch.add_point(corner.0, corner.1)?,
    });
  }
  let mut lines = Vec::new();
  for index in 0..4 {
    let line = ctx.sketch.add_line(ids[index], ids[(index + 1) % 4])?;
    lines.push(ctx.finish(line)?);
    if index % 2 == 0 {
      ctx
        .sketch
        .add_constraint(Orientation::Horizontal { a: line, b: None })?;
    } else {
      ctx.sketch.add_constraint(Orientation::Vertical { a: line, b: None })?;
    }
  }
  Ok((ids, lines))
}

/// The centre point at the middle of a construction diagonal.
fn add_center(ctx: &mut Ctx, first: &Snapped, rect: &Box2, (from, to): (EntityId, EntityId)) -> Result<(), Failure> {
  let center = realize(ctx.sketch, first)?;
  ctx
    .sketch
    .set_point(center, (rect.min.0 + rect.max.0) / 2.0, (rect.min.1 + rect.max.1) / 2.0)?;
  let diagonal = ctx.sketch.add_line(from, to)?;
  ctx.sketch.set_construction(diagonal, true)?;
  ctx.sketch.add_constraint(Position::Midpoint {
    point: center,
    line: diagonal,
  })?;
  Ok(())
}

impl Rectangle {
  pub fn new(centered: bool) -> Self {
    Self {
      centered,
      first: None,
      pointer: None,
      raw: (0.0, 0.0),
      numeric: NumericInput::new(&FIELDS).with_rule(Rule::Positive, &[0, 1]),
    }
  }

  fn bounds(&self, ctx: &Ctx) -> Option<Box2> {
    let first = self.first.as_ref()?.point;
    let snapped = ctx.snap(self.raw, Some(first));
    let pointed = snapped.point;
    let typed = (self.numeric.value(0, ctx.document), self.numeric.value(1, ctx.document));
    let sign = |delta: f64| if delta < 0.0 { -1.0 } else { 1.0 };
    let (dx, dy) = (pointed.0 - first.0, pointed.1 - first.1);
    let (w, h) = if self.centered {
      (
        typed.0.map_or(dx.abs() * 2.0, f64::abs),
        typed.1.map_or(dy.abs() * 2.0, f64::abs),
      )
    } else {
      (typed.0.map_or(dx.abs(), f64::abs), typed.1.map_or(dy.abs(), f64::abs))
    };
    let (sx, sy) = (sign(dx), sign(dy));
    let (a, b) = if self.centered {
      (
        (first.0 - w / 2.0, first.1 - h / 2.0),
        (first.0 + w / 2.0, first.1 + h / 2.0),
      )
    } else {
      let far = (first.0 + sx * w, first.1 + sy * h);
      (first, far)
    };
    let far = if typed == (None, None) && !self.centered {
      snapped
    } else {
      Snapped::free(b)
    };
    Some(Box2 {
      min: (a.0.min(b.0), a.1.min(b.1)),
      max: (a.0.max(b.0), a.1.max(b.1)),
      typed,
      far,
    })
  }

  /// The corners that are existing points or lie on a curve: the clicked corner and the one opposite it.
  fn bound_corners(&self, ctx: &mut Ctx, first: &Snapped, rect: &Box2) -> Result<[Option<EntityId>; 4], Failure> {
    let mut bound = [None; 4];
    if self.centered {
      return Ok(bound);
    }
    let from = rect.corner_at(first.point);
    bound[from] = Some(realize(ctx.sketch, first)?);
    bound[(from + 2) % 4] = Some(realize(ctx.sketch, &rect.far)?);
    Ok(bound)
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    let (Some(first), Some(rect)) = (self.first.clone(), self.bounds(ctx)) else {
      return Ok(Outcome::Ignored);
    };
    if rect.max.0 - rect.min.0 < MIN_LENGTH || rect.max.1 - rect.min.1 < MIN_LENGTH {
      return Err(Failure::new("The rectangle needs a width and a height."));
    }
    let bound = self.bound_corners(ctx, &first, &rect)?;
    let (ids, lines) = add_sides(ctx, &rect, bound)?;
    for (index, typed) in [rect.typed.0, rect.typed.1].into_iter().enumerate() {
      if let Some(value) = typed {
        let dimension = Dimension::Length {
          line: lines[index],
          value: value.abs(),
        };
        ctx.dimension(dimension, (&self.numeric, index))?;
      }
    }
    if self.centered {
      add_center(ctx, &first, &rect, (ids[0], ids[2]))?;
    }
    self.reset();
    Ok(Outcome::Committed)
  }
}

impl Rectangle {
  fn pointed(&mut self, input: Input, p: Pt, ctx: &mut Ctx) -> DrawResult {
    self.raw = p;
    if matches!(input, Input::Move(_)) {
      self.pointer = Some(ctx.snap(p, self.first.as_ref().map(|s| s.point)));
      return Ok(Outcome::Handled);
    }
    if self.first.is_none() {
      self.first = Some(ctx.snap(p, None));
      return Ok(Outcome::Handled);
    }
    self.place(ctx)
  }

  fn control(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Accept if self.first.is_some() => {
        if self.numeric.has_error(ctx.document) {
          return Err(Failure::new(self.numeric.first_error(ctx.document).unwrap_or_default()));
        }
        self.place(ctx)
      }
      Input::Back if clear_typing(&mut self.numeric) => Ok(Outcome::Handled),
      Input::Back | Input::Finish if self.first.is_some() => {
        self.reset();
        Ok(Outcome::Handled)
      }
      Input::Key(key) if self.first.is_some() => Ok(typed_key(&mut self.numeric, key)),
      _ => Ok(Outcome::Ignored),
    }
  }
}

impl Drawing for Rectangle {
  fn id(&self) -> &'static str {
    if self.centered { CENTER_ID } else { ID }
  }

  fn hint(&self) -> String {
    match (self.first.is_some(), self.centered) {
      (false, false) => "Click the first corner.".into(),
      (false, true) => "Click the center of the rectangle.".into(),
      (true, _) => "Click the other corner, or type width and height (Tab).".into(),
    }
  }

  fn is_busy(&self) -> bool {
    self.first.is_some()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) | Input::Click(p) => self.pointed(input, p, ctx),
      _ => self.control(input, ctx),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let Some(rect) = self.bounds(ctx) else {
      return Vec::new();
    };
    let ring = [
      rect.min,
      (rect.max.0, rect.min.1),
      rect.max,
      (rect.min.0, rect.max.1),
      rect.min,
    ];
    vec![ctx.band(&ring)]
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    let rect = self.bounds(ctx)?;
    let live = [mm(rect.max.0 - rect.min.0), mm(rect.max.1 - rect.min.1)];
    Some(self.numeric.boxes(&live, ctx.document))
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.first = None;
    self.numeric.clear();
  }
}
