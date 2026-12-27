//! From the picked entities to a dimension (pure), with the value the geometry has now.

use daidalos_sketch::{Dimension, EntityId, EntityKind, Sketch};

use crate::forms::expr::ExprKind;
use crate::sketching::constrain::plan::{Class, class_of};
use crate::sketching::geom::{Pt, cross, distance, dot, sub, unit};

/// The dimension tools of the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimTool {
  /// Picks the dimension by what is clicked (Fusion's D).
  Smart,
  Distance,
  Radius,
  Diameter,
  Angle,
}

impl DimTool {
  pub const ALL: [Self; 5] = [Self::Smart, Self::Distance, Self::Radius, Self::Diameter, Self::Angle];

  /// The name of the button and of its icon (`daidalos-sketch-<id>-symbolic`).
  pub fn id(self) -> &'static str {
    match self {
      Self::Smart => "dimension",
      Self::Distance => "distance",
      Self::Radius => "radius",
      Self::Diameter => "diameter",
      Self::Angle => "angle",
    }
  }

  pub fn from_id(id: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|tool| tool.id() == id)
  }

  pub fn label(self) -> &'static str {
    match self {
      Self::Smart => "Dimension",
      Self::Distance => "Distance",
      Self::Radius => "Radius",
      Self::Diameter => "Diameter",
      Self::Angle => "Angle",
    }
  }

  pub fn tip(self) -> String {
    match self {
      Self::Smart => "Dimension: click a line, circle, arc, two points, a point and a line, or two lines (D)".into(),
      Self::Distance => "Distance or line length: two points, a point and a line, or one line".into(),
      Self::Radius => "Radius of a circle or arc".into(),
      Self::Diameter => "Diameter of a circle or arc".into(),
      Self::Angle => "Angle between two lines".into(),
    }
  }
}

/// What the picks make.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
  /// Complete.
  Ready(Dimension),
  /// Complete, but another pick would make another dimension (one line: its length, or the angle to a second line).
  Maybe(Dimension),
  /// A fitting start; the text says what to pick next.
  More(String),
}

/// The ends of a line as points.
pub fn line_ends(sketch: &Sketch, id: EntityId) -> Option<(Pt, Pt)> {
  let Ok(EntityKind::Line { a, b }) = sketch.entity(id).map(|entity| &entity.kind) else {
    return None;
  };
  Some((sketch.point(*a).ok()?, sketch.point(*b).ok()?))
}

/// The distance of a point from the infinite line.
fn point_line(sketch: &Sketch, point: EntityId, line: EntityId) -> Option<f64> {
  let (a, b) = line_ends(sketch, line)?;
  let direction = unit(sub(b, a));
  Some(cross(direction, sub(sketch.point(point).ok()?, a)).abs())
}

/// The counter-clockwise angle from the direction of line `a` to the direction of line `b`, in 0 to 2 pi.
pub fn angle_between(sketch: &Sketch, a: EntityId, b: EntityId) -> Option<f64> {
  let (da, db) = (line_ends(sketch, a)?, line_ends(sketch, b)?);
  let (u, v) = (sub(da.1, da.0), sub(db.1, db.0));
  Some(cross(u, v).atan2(dot(u, v)).rem_euclid(std::f64::consts::TAU))
}

fn length_of(sketch: &Sketch, line: EntityId) -> Option<Dimension> {
  let (a, b) = line_ends(sketch, line)?;
  Some(Dimension::Length {
    line,
    value: distance(a, b),
  })
}

fn between_points(sketch: &Sketch, a: EntityId, b: EntityId) -> Result<Dimension, String> {
  let value = distance(
    sketch.point(a).map_err(|e| e.to_string())?,
    sketch.point(b).map_err(|e| e.to_string())?,
  );
  Ok(Dimension::Distance { a, b, value })
}

fn point_to_line(sketch: &Sketch, point: EntityId, line: EntityId) -> Result<Dimension, String> {
  let value = point_line(sketch, point, line).ok_or("That line is not there.")?;
  Ok(Dimension::Distance {
    a: point,
    b: line,
    value,
  })
}

/// Two lines: the angle between them, or, when they are parallel, the distance of the second from the start of the first.
fn between_lines(sketch: &Sketch, a: EntityId, b: EntityId) -> Result<Dimension, String> {
  let angle = angle_between(sketch, a, b).ok_or("Those lines are not there.")?;
  let turn = angle.min(std::f64::consts::TAU - angle);
  if turn.sin().abs() < 1e-9 || (turn - std::f64::consts::PI).abs() < 1e-9 {
    let start = start_point(sketch, a)?;
    let value = point_line(sketch, start, b).ok_or("That line is not there.")?;
    return Ok(Dimension::Distance { a: start, b, value });
  }
  if angle > std::f64::consts::PI {
    Ok(Dimension::Angle {
      a: b,
      b: a,
      value: std::f64::consts::TAU - angle,
    })
  } else {
    Ok(Dimension::Angle { a, b, value: angle })
  }
}

fn start_point(sketch: &Sketch, line: EntityId) -> Result<EntityId, String> {
  match sketch.entity(line).map(|entity| &entity.kind) {
    Ok(EntityKind::Line { a, .. }) => Ok(*a),
    _ => Err("That line is not there.".into()),
  }
}

fn round_dimension(sketch: &Sketch, id: EntityId, tool: DimTool) -> Result<Dimension, String> {
  let radius = sketch.radius(id).map_err(|error| error.to_string())?;
  let is_arc = matches!(sketch.entity(id).map(|e| &e.kind), Ok(EntityKind::Arc { .. }));
  let diameter = match tool {
    DimTool::Diameter => true,
    DimTool::Radius => false,
    _ => !is_arc,
  };
  Ok(if diameter {
    Dimension::Diameter {
      circle: id,
      value: 2.0 * radius,
    }
  } else {
    Dimension::Radius {
      circle: id,
      value: radius,
    }
  })
}

fn needs(tool: DimTool) -> String {
  let what = match tool {
    DimTool::Smart => "a line, a circle or arc, two points, a point and a line, or two lines",
    DimTool::Distance => "two points, a point and a line, or a line",
    DimTool::Radius | DimTool::Diameter => "a circle or an arc",
    DimTool::Angle => "two lines",
  };
  format!("{} needs {what}.", tool.label())
}

fn first_pick(sketch: &Sketch, tool: DimTool, (id, class): (EntityId, Class)) -> Result<Step, String> {
  match (tool, class) {
    (DimTool::Radius | DimTool::Diameter, Class::Round) | (DimTool::Smart, Class::Round) => {
      round_dimension(sketch, id, tool).map(Step::Ready)
    }
    (DimTool::Smart | DimTool::Distance, Class::Line) => {
      Ok(Step::Maybe(length_of(sketch, id).ok_or("That line is not there.")?))
    }
    (DimTool::Angle, Class::Line) => Ok(Step::More("Pick the second line.".into())),
    (DimTool::Smart | DimTool::Distance, Class::Point) => Ok(Step::More("Pick a second point or a line.".into())),
    _ => Err(needs(tool)),
  }
}

fn second_pick(sketch: &Sketch, tool: DimTool, picks: [(EntityId, Class); 2]) -> Result<Step, String> {
  let made = match (tool, picks) {
    (DimTool::Smart | DimTool::Distance, [(a, Class::Point), (b, Class::Point)]) if a != b => {
      between_points(sketch, a, b)
    }
    (DimTool::Smart | DimTool::Distance, [(point, Class::Point), (line, Class::Line)])
    | (DimTool::Smart | DimTool::Distance, [(line, Class::Line), (point, Class::Point)]) => {
      point_to_line(sketch, point, line)
    }
    (DimTool::Smart | DimTool::Angle, [(a, Class::Line), (b, Class::Line)]) if a != b => between_lines(sketch, a, b),
    _ => return Err(needs(tool)),
  };
  made.map(Step::Ready)
}

/// The dimension the picks make for the tool, with the value the geometry has, or what is missing.
pub fn plan(sketch: &Sketch, tool: DimTool, picks: &[EntityId]) -> Result<Step, String> {
  let picks: Vec<(EntityId, Class)> = picks.iter().map(|id| (*id, class_of(sketch, *id))).collect();
  match picks.as_slice() {
    [] => Ok(Step::More(needs(tool))),
    [one] => first_pick(sketch, tool, *one),
    [a, b] => second_pick(sketch, tool, [*a, *b]),
    _ => Err(needs(tool)),
  }
}

/// What the value of a dimension has to be.
pub fn expr_kind(dimension: &Dimension) -> ExprKind {
  match dimension {
    Dimension::Angle { .. } => ExprKind::Angle,
    _ => ExprKind::Length,
  }
}

/// The name of the dimension for the label of the entry and the undo step.
pub fn field_name(dimension: &Dimension) -> &'static str {
  match dimension {
    Dimension::Length { .. } => "Length",
    Dimension::Distance { .. } => "Distance",
    Dimension::Radius { .. } => "Radius",
    Dimension::Diameter { .. } => "Diameter",
    Dimension::Angle { .. } => "Angle",
  }
}
