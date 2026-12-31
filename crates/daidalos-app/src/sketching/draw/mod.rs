//! The drawing tools of sketch mode. Each is a state machine behind the `Drawing` trait: it gets pointer and key input
//! in sketch coordinates, creates entities and constraints in the working sketch when a step is complete, and draws
//! its rubber band. Completing a step reports `Committed`; the sketch tool then solves, checks and stores the sketch as
//! one undo step.

use std::fmt::Display;

use daidalos_model::document::Document;
use daidalos_sketch::{ConstraintId, Dimension, EntityId, Sketch, SketchError};

use super::geom::Pt;
use super::numeric::NumericInput;
use super::snap::{SnapEnv, SnapSettings, Snapped, resolve};
use crate::tools::event::ToolKey;
use crate::tools::overlay::{Anchor, FieldBox, OverlayItem, SketchFrame, Stroke};

pub mod arc;
pub mod circle;
pub mod ellipse;
pub mod line;
pub mod point;
pub mod polygon;
pub mod rectangle;
pub mod spline;

/// Shorter than this (mm) is no length.
pub const MIN_LENGTH: f64 = 1e-3;
/// A line that is this close to horizontal or vertical (radians, 2 degrees) is made so and constrained.
pub const AXIS_TOLERANCE: f64 = 0.034_906_585;

/// What the pointer or keyboard did, in sketch coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
  Move(Pt),
  Click(Pt),
  /// A second click in a row at a point (the first one was already given as `Click`).
  DoubleClick(Pt),
  /// Right click: end what is being drawn.
  Finish,
  /// Enter: place the next point with the typed numbers, or end when nothing is typed.
  Accept,
  /// Escape: one step back.
  Back,
  Key(ToolKey),
}

/// What a drawing did with an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
  /// Not used (Escape with nothing to step back from, a key it does not know).
  Ignored,
  /// Used; the sketch did not change.
  Handled,
  /// Used; the working sketch has a new, completed piece.
  Committed,
}

/// A problem to tell the user about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure(pub String);

impl From<SketchError> for Failure {
  fn from(error: SketchError) -> Self {
    Self(error.to_string())
  }
}

impl Failure {
  pub fn new(message: impl Display) -> Self {
    Self(message.to_string())
  }
}

pub type DrawResult = Result<Outcome, Failure>;

/// What a drawing works on and with.
pub struct Ctx<'a> {
  pub sketch: &'a mut Sketch,
  pub document: &'a Document,
  pub frame: SketchFrame,
  /// New geometry is construction geometry.
  pub construction: bool,
  /// The snap distance in mm.
  pub tolerance: f64,
  /// The grid spacing when the grid snaps.
  pub grid: Option<f64>,
  /// Alt is held: no automatic horizontal or vertical (the line is drawn where the pointer is).
  pub no_inference: bool,
  /// The dimensions this input made from a typed expression (`width / 2`, not a plain number): the constraint and the
  /// text. The sketch tool keeps them with the step, so a parameter that changes drives the sketch.
  pub expressions: &'a mut Vec<(ConstraintId, String)>,
  /// What the snapping looks at besides the sketch: switches, projected geometry, bodies (T-37).
  pub env: &'a SnapEnv,
  /// The selected entities; the edit tools (offset, mirror, patterns) take them as their input and may select more.
  pub selected: &'a mut Vec<EntityId>,
  /// Things to tell the user after the input (the constraints a trim had to drop), shown as a toast.
  pub notes: &'a mut Vec<String>,
  /// Counts the changes of the working sketch (and of what is drawn of it): a preview made for one value is still good.
  pub rev: u64,
}

impl Ctx<'_> {
  /// Where the pointer at `raw` snaps to, with `from` as the start of what is being drawn. With Alt held nothing snaps.
  pub fn snap(&self, raw: Pt, from: Option<Pt>) -> Snapped {
    if self.no_inference {
      return Snapped::free(raw);
    }
    resolve(
      self.sketch,
      raw,
      &SnapSettings {
        tolerance: self.tolerance,
        grid: self.grid,
        from,
        env: self.env,
      },
    )
  }

  pub fn anchor(&self, p: Pt) -> Anchor {
    Anchor::Sketch {
      frame: self.frame,
      u: p.0,
      v: p.1,
    }
  }

  /// A polyline of the rubber band.
  pub fn band(&self, points: &[Pt]) -> OverlayItem {
    OverlayItem::Polyline {
      points: points.iter().map(|p| self.anchor(*p)).collect(),
      closed: false,
      stroke: Stroke::Preview,
    }
  }

  pub fn mark(&self, p: Pt) -> OverlayItem {
    OverlayItem::Point {
      at: self.anchor(p),
      stroke: Stroke::Preview,
    }
  }

  /// Adds a dimension with the value that was typed in field `field` of the entry; when it was typed as an expression, the
  /// text is kept with the dimension.
  pub fn dimension(&mut self, dimension: Dimension, (typed, field): (&NumericInput, usize)) -> Result<(), Failure> {
    let id = self.sketch.add_constraint(dimension)?;
    let value = self.sketch.dimension_value(id)?;
    let same = typed.value(field, self.document).is_some_and(|v| Some(v) == value);
    if let (Some(text), true) = (typed.expression(field, self.document), same) {
      self.expressions.push((id, text));
    }
    Ok(())
  }

  /// Marks the entity as construction geometry when the tool draws that.
  pub fn finish(&mut self, id: EntityId) -> Result<EntityId, Failure> {
    if self.construction {
      self.sketch.set_construction(id, true)?;
    }
    Ok(id)
  }
}

/// What a drawing asks the sketch tool to do besides changing the sketch.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
  /// Open the panel of a pattern for these entities (a circular one around `center`).
  Pattern {
    circular: bool,
    entities: Vec<EntityId>,
    center: Pt,
  },
}

/// A drawing tool.
pub trait Drawing {
  /// The name of its button.
  fn id(&self) -> &'static str;
  /// What to do next.
  fn hint(&self) -> String;
  /// Whether it is in the middle of a shape (Escape then steps back instead of leaving the tool).
  fn is_busy(&self) -> bool;
  fn input(&mut self, input: Input, ctx: &mut Ctx) -> DrawResult;
  /// The rubber band and what has been placed so far.
  fn overlay(&self, ctx: &Ctx) -> Vec<OverlayItem>;
  /// The text boxes next to the pointer while a shape is in progress.
  fn readout(&self, ctx: &Ctx) -> Option<Vec<FieldBox>>;
  /// Where the pointer snapped to last (the marker).
  fn pointer(&self) -> Option<&Snapped>;
  /// Forgets what is in progress (the document changed under it).
  fn reset(&mut self);
  /// A request for the sketch tool that the last input made, taken once.
  fn take_request(&mut self) -> Option<Request> {
    None
  }
}

type Maker = fn() -> Box<dyn Drawing>;

/// The drawing tools: id, short label, tip, and how to make one. The order is the order of the palette.
const TOOLS: [(&str, &str, &str, Maker); 11] = [
  (line::ID, "Line", "Line", || Box::new(line::Line::default())),
  (rectangle::ID, "Rect", "Rectangle", || {
    Box::new(rectangle::Rectangle::new(false))
  }),
  (rectangle::CENTER_ID, "Rect C", "Center Rectangle", || {
    Box::new(rectangle::Rectangle::new(true))
  }),
  (circle::ID, "Circle", "Circle", || Box::new(circle::Circle::new(false))),
  (circle::THREE_ID, "Circle 3P", "3-Point Circle", || {
    Box::new(circle::Circle::new(true))
  }),
  (arc::THREE_ID, "Arc 3P", "3-Point Arc", || {
    Box::new(arc::Arc::new(false))
  }),
  (arc::CENTER_ID, "Arc C", "Center Arc", || Box::new(arc::Arc::new(true))),
  (ellipse::ID, "Ellipse", "Ellipse", || {
    Box::new(ellipse::Ellipse::default())
  }),
  (polygon::ID, "Polygon", "Polygon", || {
    Box::new(polygon::Polygon::default())
  }),
  (point::ID, "Point", "Point", || Box::new(point::PointTool::default())),
  (spline::ID, "Spline", "Spline", || Box::new(spline::Spline::default())),
];

/// Makes the drawing of a palette button.
pub fn drawing(id: &str) -> Option<Box<dyn Drawing>> {
  let own = TOOLS.iter().find(|tool| tool.0 == id).map(|tool| tool.3());
  own.or_else(|| super::edit::edit_tool(id))
}

/// The buttons of the palette in order: id, short label and tip.
pub fn buttons() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
  TOOLS.iter().map(|tool| (tool.0, tool.1, tool.2))
}

/// The name of a drawing for the undo label.
pub fn name_of(id: &str) -> &'static str {
  let own = TOOLS.iter().find(|tool| tool.0 == id).map(|tool| tool.2);
  own
    .or_else(|| {
      super::edit::EDIT_TOOLS
        .iter()
        .find(|tool| tool.0 == id)
        .map(|tool| tool.1)
    })
    .unwrap_or("Sketch")
}

/// Escape while a number is being typed clears the number first.
pub fn clear_typing(numeric: &mut NumericInput) -> bool {
  let typing = numeric.is_typing();
  if typing {
    numeric.clear();
  }
  typing
}

/// A key for the numeric entry: used, or left to others.
pub fn typed_key(numeric: &mut NumericInput, key: ToolKey) -> Outcome {
  if numeric.key(key) {
    Outcome::Handled
  } else {
    Outcome::Ignored
  }
}

/// A number for the readout: at most 3 decimals, no trailing zeros.
fn number(value: f64) -> String {
  if value.is_finite() && value.abs() >= 1e9 {
    return scientific(value);
  }
  let text = format!("{value:.3}");
  let text = text.trim_end_matches('0').trim_end_matches('.');
  if text == "-0" {
    "0".to_string()
  } else {
    text.to_string()
  }
}

/// A huge number as `1.5e300`: no toast or box holds a number with hundreds of digits.
fn scientific(value: f64) -> String {
  let text = format!("{value:.3e}");
  let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
  let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
  format!("{mantissa}e{exponent}")
}

/// A value of a text box as the live readout shows it (millimetres, degrees or a plain number).
pub fn number_text(kind: crate::forms::expr::ExprKind, value: f64) -> String {
  match kind {
    crate::forms::expr::ExprKind::Length => mm(value),
    crate::forms::expr::ExprKind::Angle => degrees(value),
    _ => number(value),
  }
}

pub fn mm(value: f64) -> String {
  format!("{} mm", number(value))
}

pub fn degrees(radians: f64) -> String {
  format!("{} deg", number(radians.to_degrees()))
}

#[cfg(test)]
pub mod testing;
