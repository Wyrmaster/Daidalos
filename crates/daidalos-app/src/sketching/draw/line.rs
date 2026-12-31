//! The Line tool: click a start, click each end, a chain of connected segments. A segment that is nearly horizontal or
//! vertical is made so and gets the constraint; typed length and angle replace the pointer (the length also becomes a
//! dimension). Right click, Enter, a double click or Escape ends the chain; ending on the first point closes it.

use daidalos_sketch::{Dimension, EntityId, Orientation};

use super::{
  AXIS_TOLERANCE, Ctx, DrawResult, Drawing, Failure, Input, MIN_LENGTH, Outcome, clear_typing, degrees, mm, typed_key,
};
use crate::forms::expr::ExprKind;
use crate::sketching::geom::{Pt, add, angle_of, distance, scale, sub};
use crate::sketching::numeric::{Field, NumericInput, Rule};
use crate::sketching::snap::{Snapped, Target, realize};
use crate::tools::overlay::{FieldBox, OverlayItem};

pub const ID: &str = "line";

const FIELDS: [Field; 2] = [
  Field {
    label: "Length",
    kind: ExprKind::Length,
  },
  Field {
    label: "Angle",
    kind: ExprKind::Angle,
  },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
  Horizontal,
  Vertical,
}

/// Where the segment being drawn ends.
struct Segment {
  end: Snapped,
  /// A length that was typed (it becomes a dimension).
  typed_length: Option<f64>,
  axis: Option<Axis>,
}

pub struct Line {
  start: Option<Snapped>,
  first: Option<EntityId>,
  pointer: Option<Snapped>,
  raw: Pt,
  numeric: NumericInput,
}

impl Default for Line {
  fn default() -> Self {
    Self {
      start: None,
      first: None,
      pointer: None,
      raw: (0.0, 0.0),
      numeric: NumericInput::new(&FIELDS).with_rule(Rule::NonZero, &[0]),
    }
  }
}

/// Makes a nearly horizontal or vertical end exact.
///
/// Only for a free end (not on the grid, not snapped to anything), and not while Alt is held. The marker says
/// `Horizontal` or `Vertical` while it applies.
fn axis_aligned(start: Pt, end: Snapped, suppressed: bool) -> (Snapped, Option<Axis>) {
  if suppressed || end.target != Target::Free {
    return (end, None);
  }
  let d = sub(end.point, start);
  if d.0.hypot(d.1) < MIN_LENGTH {
    return (end, None);
  }
  let angle = d.1.atan2(d.0).abs();
  let near = |target: f64| (angle - target).abs() < AXIS_TOLERANCE;
  if near(0.0) || near(std::f64::consts::PI) {
    (
      Snapped {
        point: (end.point.0, start.1),
        label: "Horizontal",
        ..end
      },
      Some(Axis::Horizontal),
    )
  } else if near(std::f64::consts::FRAC_PI_2) {
    (
      Snapped {
        point: (start.0, end.point.1),
        label: "Vertical",
        ..end
      },
      Some(Axis::Vertical),
    )
  } else {
    (end, None)
  }
}

fn constrain_axis(ctx: &mut Ctx, line: EntityId, axis: Option<Axis>) -> Result<(), Failure> {
  match axis {
    Some(Axis::Horizontal) => ctx
      .sketch
      .add_constraint(Orientation::Horizontal { a: line, b: None })?,
    Some(Axis::Vertical) => ctx.sketch.add_constraint(Orientation::Vertical { a: line, b: None })?,
    None => return Ok(()),
  };
  Ok(())
}

impl Line {
  fn segment(&self, ctx: &Ctx) -> Option<Segment> {
    let start = self.start.as_ref()?;
    let pointed = ctx.snap(self.raw, Some(start.point));
    let (length, angle) = (self.numeric.value(0, ctx.document), self.numeric.value(1, ctx.document));
    if length.is_none() && angle.is_none() {
      let (end, axis) = axis_aligned(start.point, pointed, ctx.no_inference);
      return Some(Segment {
        end,
        typed_length: None,
        axis,
      });
    }
    let d = sub(pointed.point, start.point);
    let (length, angle) = (
      length.unwrap_or_else(|| d.0.hypot(d.1)),
      angle.unwrap_or_else(|| d.1.atan2(d.0)),
    );
    // A negative length only turns the direction round; the dimension is the size.
    let end = add(start.point, scale((angle.cos(), angle.sin()), length));
    Some(Segment {
      end: Snapped::free(end),
      typed_length: self.numeric.value(0, ctx.document).map(f64::abs),
      axis: None,
    })
  }

  fn place(&mut self, ctx: &mut Ctx) -> DrawResult {
    let (Some(start), Some(segment)) = (self.start.clone(), self.segment(ctx)) else {
      return Ok(Outcome::Ignored);
    };
    if distance(start.point, segment.end.point) < MIN_LENGTH {
      if self.numeric.is_typing() {
        return Err(Failure::new("A line needs a length greater than zero."));
      }
      return Ok(Outcome::Handled);
    }
    let a = realize(ctx.sketch, &start)?;
    let b = realize(ctx.sketch, &segment.end)?;
    if a == b {
      return Err(Failure::new("The line would start and end at the same point."));
    }
    let line = ctx.sketch.add_line(a, b)?;
    ctx.finish(line)?;
    constrain_axis(ctx, line, segment.axis)?;
    self.continue_from(ctx, [a, b, line], segment.typed_length)
  }

  fn continue_from(&mut self, ctx: &mut Ctx, [a, b, line]: [EntityId; 3], typed: Option<f64>) -> DrawResult {
    if let Some(value) = typed {
      ctx.dimension(Dimension::Length { line, value }, (&self.numeric, 0))?;
    }
    let first = *self.first.get_or_insert(a);
    self.numeric.clear();
    if b == first {
      self.reset();
    } else {
      let at = ctx.sketch.point(b)?;
      self.start = Some(Snapped {
        point: at,
        target: Target::Point(b),
        label: "",
      });
    }
    Ok(Outcome::Committed)
  }

  fn end_chain(&mut self) -> DrawResult {
    let busy = self.is_busy();
    self.reset();
    Ok(if busy { Outcome::Handled } else { Outcome::Ignored })
  }
}

impl Line {
  fn typing(&self) -> bool {
    self.start.is_some() && self.numeric.is_typing()
  }

  fn pointed(&mut self, input: Input, p: Pt, ctx: &mut Ctx) -> DrawResult {
    self.raw = p;
    if matches!(input, Input::Move(_)) {
      let snapped = ctx.snap(p, self.start.as_ref().map(|s| s.point));
      self.pointer = Some(match &self.start {
        Some(start) => axis_aligned(start.point, snapped, ctx.no_inference).0,
        None => snapped,
      });
      return Ok(Outcome::Handled);
    }
    if self.start.is_none() {
      self.first = None;
      self.start = Some(ctx.snap(p, None));
      return Ok(Outcome::Handled);
    }
    self.place(ctx)
  }

  fn control(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Accept if self.typing() => {
        if self.numeric.has_error(ctx.document) {
          return Err(Failure::new(self.numeric.first_error(ctx.document).unwrap_or_default()));
        }
        self.place(ctx)
      }
      Input::DoubleClick(_) | Input::Finish | Input::Accept => self.end_chain(),
      Input::Back if clear_typing(&mut self.numeric) => Ok(Outcome::Handled),
      Input::Back => self.end_chain(),
      Input::Key(key) if self.start.is_some() => Ok(typed_key(&mut self.numeric, key)),
      _ => Ok(Outcome::Ignored),
    }
  }
}

impl Drawing for Line {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    if self.start.is_some() {
      "Click the end of the line. Type a length (Tab: angle). Right click or Enter ends the chain.".into()
    } else {
      "Click the start of the line.".into()
    }
  }

  fn is_busy(&self) -> bool {
    self.start.is_some()
  }

  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult {
    match input {
      Input::Move(p) | Input::Click(p) => self.pointed(input, p, ctx),
      _ => self.control(input, ctx),
    }
  }

  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem> {
    let (Some(start), Some(segment)) = (self.start.as_ref(), self.segment(ctx)) else {
      return Vec::new();
    };
    vec![ctx.band(&[start.point, segment.end.point]), ctx.mark(start.point)]
  }

  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>> {
    let (start, segment) = (self.start.as_ref()?, self.segment(ctx)?);
    let d = sub(segment.end.point, start.point);
    let live = [
      mm(distance(start.point, segment.end.point)),
      degrees(angle_of((0.0, 0.0), d)),
    ];
    Some(self.numeric.boxes(&live, ctx.document))
  }

  fn pointer(&self) -> Option<&Snapped> {
    self.pointer.as_ref()
  }

  fn reset(&mut self) {
    self.start = None;
    self.first = None;
    self.numeric.clear();
  }
}
