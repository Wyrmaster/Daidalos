//! From the picked entities to constraints (pure): whether the combination fits the tool, what is still missing, and the
//! constraints to add. The same function serves "select first, then press the tool" and "press the tool, then pick".

use daidalos_sketch::{Constraint, EntityId, EntityKind, Orientation, Position, Sketch};

use super::kind::ConstraintTool;

/// What the picks make.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
  /// Complete: add these.
  Ready(Vec<Constraint>),
  /// A fitting start; the text says what to pick next.
  More(String),
}

/// What an entity is, for the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
  Point,
  Line,
  /// A circle or an arc.
  Round,
  Ellipse,
  Other,
}

pub fn class_of(sketch: &Sketch, id: EntityId) -> Class {
  match sketch.entity(id).map(|entity| &entity.kind) {
    Ok(EntityKind::Point { .. }) => Class::Point,
    Ok(EntityKind::Line { .. }) => Class::Line,
    Ok(EntityKind::Circle { .. } | EntityKind::Arc { .. }) => Class::Round,
    Ok(EntityKind::Ellipse { .. }) => Class::Ellipse,
    _ => Class::Other,
  }
}

type Pick = (EntityId, Class);

fn wrong(tool: ConstraintTool) -> String {
  format!("{} needs {}.", tool.label(), tool.needs())
}

fn ready(constraints: impl IntoIterator<Item = Constraint>) -> Result<Plan, String> {
  Ok(Plan::Ready(constraints.into_iter().collect()))
}

fn more(text: &str) -> Result<Plan, String> {
  Ok(Plan::More(text.into()))
}

/// The constraints the picks make for the tool, or what is missing, or why they do not fit.
pub fn plan(sketch: &Sketch, tool: ConstraintTool, picks: &[EntityId]) -> Result<Plan, String> {
  let picks: Vec<Pick> = picks.iter().map(|id| (*id, class_of(sketch, *id))).collect();
  if picks.is_empty() {
    return more(&format!("Pick {}.", tool.needs()));
  }
  match tool {
    ConstraintTool::Horizontal | ConstraintTool::Vertical => axis(tool, &picks),
    ConstraintTool::Parallel | ConstraintTool::Perpendicular => line_pairs(tool, &picks),
    ConstraintTool::Tangent => tangent(&picks),
    ConstraintTool::Equal => equal(&picks),
    _ => position_plan(sketch, tool, &picks),
  }
}

/// The tools that place points.
fn position_plan(sketch: &Sketch, tool: ConstraintTool, picks: &[Pick]) -> Result<Plan, String> {
  match tool {
    ConstraintTool::Coincident => coincident(picks),
    ConstraintTool::Concentric => concentric(picks),
    ConstraintTool::Midpoint => midpoint(picks),
    ConstraintTool::Symmetric => symmetric(picks),
    _ => fix(sketch, picks),
  }
}

fn is_curve(class: Class) -> bool {
  matches!(class, Class::Line | Class::Round)
}

fn coincident(picks: &[Pick]) -> Result<Plan, String> {
  let tool = ConstraintTool::Coincident;
  match picks {
    [(_, class)] if *class == Class::Point || is_curve(*class) => more("Pick the second entity."),
    [(a, Class::Point), (b, class)] if *class == Class::Point || is_curve(*class) => {
      ready([Position::Coincident { a: *a, b: *b }.into()])
    }
    [(curve, class), (point, Class::Point)] if is_curve(*class) => {
      ready([Position::Coincident { a: *point, b: *curve }.into()])
    }
    _ => Err(wrong(tool)),
  }
}

fn axis(tool: ConstraintTool, picks: &[Pick]) -> Result<Plan, String> {
  let make = |a, b| -> Constraint {
    match tool {
      ConstraintTool::Horizontal => Orientation::Horizontal { a, b }.into(),
      _ => Orientation::Vertical { a, b }.into(),
    }
  };
  if picks.iter().all(|(_, class)| *class == Class::Line) {
    return ready(picks.iter().map(|(line, _)| make(*line, None)));
  }
  match picks {
    [(_, Class::Point)] => more("Pick the second point."),
    [(a, Class::Point), (b, Class::Point)] => ready([make(*a, Some(*b))]),
    _ => Err(wrong(tool)),
  }
}

fn line_pairs(tool: ConstraintTool, picks: &[Pick]) -> Result<Plan, String> {
  if !picks.iter().all(|(_, class)| *class == Class::Line) {
    return Err(wrong(tool));
  }
  let (first, _) = picks[0];
  if picks.len() < 2 {
    return more("Pick the second line.");
  }
  ready(picks[1..].iter().map(|(other, _)| -> Constraint {
    match tool {
      ConstraintTool::Parallel => Orientation::Parallel { a: first, b: *other }.into(),
      _ => Orientation::Perpendicular { a: first, b: *other }.into(),
    }
  }))
}

fn tangent(picks: &[Pick]) -> Result<Plan, String> {
  match picks {
    [(_, class)] if is_curve(*class) => more("Pick the second line, circle or arc."),
    [(a, _), (b, _)] if is_curve_pair(picks) => ready([Orientation::Tangent { a: *a, b: *b }.into()]),
    _ => Err(wrong(ConstraintTool::Tangent)),
  }
}

/// A line and a round, or two rounds (not two lines).
fn is_curve_pair(picks: &[Pick]) -> bool {
  matches!(
    picks,
    [(_, Class::Line), (_, Class::Round)] | [(_, Class::Round), (_, Class::Line | Class::Round)]
  )
}

fn equal(picks: &[Pick]) -> Result<Plan, String> {
  let (first, class) = picks[0];
  if !matches!(class, Class::Line | Class::Round) || picks.iter().any(|(_, other)| *other != class) {
    return Err(wrong(ConstraintTool::Equal));
  }
  if picks.len() < 2 {
    return more("Pick the second line, circle or arc of the same kind.");
  }
  ready(
    picks[1..]
      .iter()
      .map(|(other, _)| Orientation::Equal { a: first, b: *other }.into()),
  )
}

fn concentric(picks: &[Pick]) -> Result<Plan, String> {
  let has_centre = |class: Class| matches!(class, Class::Point | Class::Round | Class::Ellipse);
  if picks.len() > 2 || !picks.iter().all(|(_, class)| has_centre(*class)) {
    return Err(wrong(ConstraintTool::Concentric));
  }
  match picks {
    [_] => more("Pick the second circle, arc, ellipse or point."),
    [(a, _), (b, _)] => ready([Position::Concentric { a: *a, b: *b }.into()]),
    _ => Err(wrong(ConstraintTool::Concentric)),
  }
}

fn midpoint(picks: &[Pick]) -> Result<Plan, String> {
  match picks {
    [(_, Class::Point | Class::Line)] => more("Pick the line, or the point."),
    [(point, Class::Point), (line, Class::Line)] | [(line, Class::Line), (point, Class::Point)] => {
      ready([Position::Midpoint {
        point: *point,
        line: *line,
      }
      .into()])
    }
    _ => Err(wrong(ConstraintTool::Midpoint)),
  }
}

/// The ids of the picks of one class.
fn of_class(picks: &[Pick], wanted: Class) -> Vec<EntityId> {
  picks
    .iter()
    .filter(|(_, class)| *class == wanted)
    .map(|(id, _)| *id)
    .collect()
}

fn symmetric(picks: &[Pick]) -> Result<Plan, String> {
  let (points, lines) = (of_class(picks, Class::Point), of_class(picks, Class::Line));
  if points.len() > 2 || lines.len() > 1 || points.len() + lines.len() != picks.len() {
    return Err(wrong(ConstraintTool::Symmetric));
  }
  match (points.as_slice(), lines.as_slice()) {
    ([a, b], [axis]) => ready([Position::Symmetric {
      a: *a,
      b: *b,
      axis: *axis,
    }
    .into()]),
    ([_, _], []) => more("Pick the line that is the axis."),
    (_, []) => more("Pick two points and the line that is the axis."),
    _ => more("Pick the two points."),
  }
}

/// The points a pick stands for when it is fixed: a point itself, the ends of a line, the centre of a round or an ellipse.
fn fixed_points(sketch: &Sketch, id: EntityId) -> Vec<EntityId> {
  match sketch.entity(id).map(|entity| &entity.kind) {
    Ok(EntityKind::Point { .. }) => vec![id],
    Ok(EntityKind::Line { a, b }) => vec![*a, *b],
    Ok(EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. } | EntityKind::Ellipse { center, .. }) => {
      vec![*center]
    }
    Ok(EntityKind::Spline { points, .. }) => points.clone(),
    Err(_) => Vec::new(),
  }
}

/// The points that carry a `Fix` constraint already.
fn already_fixed(sketch: &Sketch) -> Vec<EntityId> {
  sketch
    .constraints()
    .filter_map(|(_, constraint)| match constraint {
      Constraint::Position(Position::Fix { point, .. }) => Some(*point),
      _ => None,
    })
    .collect()
}

fn fix(sketch: &Sketch, picks: &[Pick]) -> Result<Plan, String> {
  let mut points: Vec<EntityId> = Vec::new();
  for (id, _) in picks {
    for point in fixed_points(sketch, *id) {
      if !points.contains(&point) {
        points.push(point);
      }
    }
  }
  if points.is_empty() {
    return Err(wrong(ConstraintTool::Fix));
  }
  let fixed = already_fixed(sketch);
  points.retain(|point| !fixed.contains(point));
  if points.is_empty() {
    return Err("Everything that was picked is fixed already.".into());
  }
  let mut made = Vec::new();
  for point in points {
    let (x, y) = sketch.point(point).map_err(|error| error.to_string())?;
    made.push(Position::Fix { point, x, y }.into());
  }
  ready(made)
}
