//! The size of a selected element in text boxes (T-145): a selected circle shows its radius and diameter, a line its length
//! and angle, a rectangle its width and height, in the same boxes as while drawing. Tab jumps between the boxes, typing and
//! Enter change the element as one undo step, through the same path as a dimension edit (an existing dimension gets the new
//! value, else one is added).

use std::collections::HashSet;

use daidalos_model::document::Document;
use daidalos_sketch::{
  Constraint, ConstraintId, Dimension, EntityId, EntityKind, Profile, ProfileShape, Sketch, SolveOptions, SolveStatus,
};

use super::constrain::apply::{COLLAPSED, Refusal, apply, revalue};
use super::draw::{degrees, mm};
use super::geom::{Pt, angle_of, distance};
use super::numeric::{Field, NumericInput, Rule};
use super::work::Work;
use crate::forms::expr::ExprKind;
use crate::tools::event::ToolKey;
use crate::tools::overlay::{Anchor, OverlayItem};
use crate::tools::tool::ToolHost;

/// How close (mm) the sides of a rectangle have to be to the axes.
const AXIS_EPSILON: f64 = 1e-6;
/// How far (radians) a typed angle may be missed before the constraints are blamed.
const ANGLE_EPSILON: f64 = 1e-6;

/// What is selected and what its boxes change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
  Circle(EntityId),
  Line(EntityId),
  /// A rectangle of four axis-aligned lines: the width is the length of `horizontal`, the height the one of `vertical`.
  Rectangle {
    horizontal: EntityId,
    vertical: EntityId,
  },
}

const fn length_field(label: &'static str) -> Field {
  Field {
    label,
    kind: ExprKind::Length,
  }
}

const CIRCLE: [Field; 2] = [length_field("Radius"), length_field("Diameter")];
const RECTANGLE: [Field; 2] = [length_field("Width"), length_field("Height")];
const LINE: [Field; 2] = [
  length_field("Length"),
  Field {
    label: "Angle",
    kind: ExprKind::Angle,
  },
];

/// The boxes of the selected element and what was typed in them.
#[derive(Clone, Debug, PartialEq)]
pub struct ElementEntry {
  pub target: Target,
  pub numeric: NumericInput,
}

impl ElementEntry {
  pub fn new(target: Target) -> Self {
    let numeric = match target {
      Target::Circle(_) => NumericInput::linked(&CIRCLE, 2.0),
      Target::Line(_) => NumericInput::new(&LINE).with_rule(Rule::Positive, &[0]),
      Target::Rectangle { .. } => NumericInput::new(&RECTANGLE).with_rule(Rule::Positive, &[0, 1]),
    };
    Self { target, numeric }
  }
}

/// The two sides of a rectangle profile: its outer loop is four lines, two horizontal and two vertical, and it has no hole.
fn rectangle_of(sketch: &Sketch, profile: &Profile) -> Option<Target> {
  if !profile.holes.is_empty() || profile.outer.curves.len() != 4 {
    return None;
  }
  let (mut horizontal, mut vertical) = (None, None);
  for curve in &profile.outer.curves {
    let ProfileShape::Line { start, end } = curve.shape else {
      return None;
    };
    if !matches!(
      sketch.entity(curve.entity).map(|entity| &entity.kind),
      Ok(EntityKind::Line { .. })
    ) {
      return None;
    }
    if (start.1 - end.1).abs() < AXIS_EPSILON {
      horizontal.get_or_insert(curve.entity);
    } else if (start.0 - end.0).abs() < AXIS_EPSILON {
      vertical.get_or_insert(curve.entity);
    } else {
      return None;
    }
  }
  Some(Target::Rectangle {
    horizontal: horizontal?,
    vertical: vertical?,
  })
}

/// The element that the selection stands for: one circle or line, one selected profile that is a rectangle, or the four
/// lines of one. Everything else (several things, arcs, splines) has no boxes.
pub fn target_of(sketch: &Sketch, profiles: &[Profile], selected: &[EntityId], regions: &[u64]) -> Option<Target> {
  match (selected, regions) {
    ([entity], []) => single(sketch, *entity),
    ([], [region]) => {
      let profile = profiles.iter().find(|profile| profile.id.value() == *region)?;
      rectangle_of(sketch, profile)
    }
    (lines, []) if lines.len() == 4 => rectangle_of_lines(sketch, profiles, lines),
    _ => None,
  }
}

/// A selected circle or line.
fn single(sketch: &Sketch, entity: EntityId) -> Option<Target> {
  match sketch.entity(entity).ok()?.kind {
    EntityKind::Circle { .. } => Some(Target::Circle(entity)),
    EntityKind::Line { .. } => Some(Target::Line(entity)),
    _ => None,
  }
}

/// The rectangle whose four sides are exactly these lines.
fn rectangle_of_lines(sketch: &Sketch, profiles: &[Profile], lines: &[EntityId]) -> Option<Target> {
  let wanted: HashSet<EntityId> = lines.iter().copied().collect();
  let profile = profiles.iter().find(|profile| {
    let outer: HashSet<EntityId> = profile.outer.curves.iter().map(|curve| curve.entity).collect();
    outer == wanted
  })?;
  rectangle_of(sketch, profile)
}

/// The ends of a line.
fn ends(sketch: &Sketch, line: EntityId) -> Option<(Pt, Pt)> {
  let EntityKind::Line { a, b } = sketch.entity(line).ok()?.kind else {
    return None;
  };
  Some((sketch.point(a).ok()?, sketch.point(b).ok()?))
}

fn length_of(sketch: &Sketch, line: EntityId) -> Option<f64> {
  ends(sketch, line).map(|(a, b)| distance(a, b))
}

/// The values the boxes show now, one text per box.
pub fn live(sketch: &Sketch, target: Target) -> Option<Vec<String>> {
  Some(match target {
    Target::Circle(circle) => {
      let radius = sketch.radius(circle).ok()?;
      vec![mm(radius), mm(radius * 2.0)]
    }
    Target::Line(line) => {
      let (a, b) = ends(sketch, line)?;
      vec![mm(distance(a, b)), degrees(angle_of(a, b))]
    }
    Target::Rectangle { horizontal, vertical } => {
      vec![mm(length_of(sketch, horizontal)?), mm(length_of(sketch, vertical)?)]
    }
  })
}

/// Where the boxes stand: at the right edge of a circle, the end of a line, the top right corner of a rectangle.
pub fn anchor_of(sketch: &Sketch, target: Target) -> Option<Pt> {
  match target {
    Target::Circle(circle) => {
      let EntityKind::Circle { center, .. } = sketch.entity(circle).ok()?.kind else {
        return None;
      };
      let (x, y) = sketch.point(center).ok()?;
      Some((x + sketch.radius(circle).ok()?, y))
    }
    Target::Line(line) => ends(sketch, line).map(|(_, b)| b),
    Target::Rectangle { horizontal, vertical } => {
      let (h, v) = (ends(sketch, horizontal)?, ends(sketch, vertical)?);
      Some((h.0.0.max(h.1.0), v.0.1.max(v.1.1)))
    }
  }
}

/// The dimension of the element that already says this size, if there is one.
fn dimension_of(sketch: &Sketch, wanted: impl Fn(&Dimension) -> bool) -> Option<ConstraintId> {
  sketch.constraints().find_map(|(id, constraint)| match constraint {
    Constraint::Dimension(dimension) if wanted(dimension) => Some(id),
    _ => None,
  })
}

/// Gives `line` this length: its dimension gets the value, or a dimension is added.
fn set_length(sketch: &mut Sketch, line: EntityId, value: f64) -> Result<ConstraintId, Refusal> {
  let known = dimension_of(
    sketch,
    |dimension| matches!(dimension, Dimension::Length { line: l, .. } if *l == line),
  );
  match known {
    Some(id) => revalue(sketch, id, value).map(|()| id),
    None => apply(sketch, &[Dimension::Length { line, value }.into()]).map(|ids| ids[0]),
  }
}

/// The dimension of `circle` that says its radius (`diameter`: its diameter).
fn circle_dimension(sketch: &Sketch, circle: EntityId, diameter: bool) -> Option<ConstraintId> {
  dimension_of(sketch, |dimension| match dimension {
    Dimension::Radius { circle: c, .. } => !diameter && *c == circle,
    Dimension::Diameter { circle: c, .. } => diameter && *c == circle,
    _ => false,
  })
}

/// Gives `circle` this radius, as the dimension it has (a radius or a diameter), or adds one of the kind that was typed.
/// The flag says whether that dimension is of the kind that was typed.
fn set_radius(
  sketch: &mut Sketch,
  circle: EntityId,
  radius: f64,
  diameter: bool,
) -> Result<(ConstraintId, bool), Refusal> {
  if let Some(id) = circle_dimension(sketch, circle, false) {
    return revalue(sketch, id, radius).map(|()| (id, !diameter));
  }
  if let Some(id) = circle_dimension(sketch, circle, true) {
    return revalue(sketch, id, radius * 2.0).map(|()| (id, diameter));
  }
  let dimension = if diameter {
    Dimension::Diameter {
      circle,
      value: radius * 2.0,
    }
  } else {
    Dimension::Radius { circle, value: radius }
  };
  apply(sketch, &[dimension.into()]).map(|ids| (ids[0], true))
}

/// Turns the line about its start point to this angle (radians), keeping its length; the constraints keep holding, so a
/// line that is horizontal or at a fixed angle to another one refuses.
fn set_angle(sketch: &mut Sketch, line: EntityId, angle: f64) -> Result<(), Refusal> {
  let (Some((a, b)), Ok(entity)) = (ends(sketch, line), sketch.entity(line)) else {
    return Err("The line is gone.".to_string().into());
  };
  let EntityKind::Line { b: end, .. } = entity.kind else {
    return Err("The line is gone.".to_string().into());
  };
  let reach = distance(a, b);
  let target = (a.0 + reach * angle.cos(), a.1 + reach * angle.sin());
  sketch
    .set_point(end, target.0, target.1)
    .map_err(|error| Refusal::from(error.to_string()))?;
  let solved = sketch.solve(&SolveOptions::default());
  let turned = ends(sketch, line).map(|(a, b)| angle_of(a, b));
  let missed = turned.is_none_or(|turned| (turned - angle).sin().abs() > ANGLE_EPSILON);
  if missed || solved.is_ok_and(|report| report.status != SolveStatus::Converged) {
    return Err("The constraints of the line keep its angle.".to_string().into());
  }
  Ok(())
}

/// The value typed into box `field`; `None` when it is empty or wrong.
fn typed_value(numeric: &NumericInput, field: usize, document: &Document) -> Option<f64> {
  numeric
    .value(field, document)
    .filter(|_| !numeric.text(field).is_empty())
}

impl Work {
  /// Makes the boxes follow the selection: they exist while exactly one circle, line or rectangle is selected and no tool is
  /// working; what was typed stays while the same element stays selected.
  pub fn sync_element(&mut self) {
    let idle = self.drawing.is_none() && self.constrain.is_none() && self.dimension.is_none() && self.panel.is_none();
    let target = idle
      .then(|| target_of(&self.sketch, &self.profiles, &self.selected, &self.profile_selected))
      .flatten();
    let known = self.element.as_ref().map(|entry| entry.target);
    match target {
      Some(target) if known == Some(target) => {}
      Some(target) => self.element = Some(ElementEntry::new(target)),
      None => self.element = None,
    }
  }

  /// A key for the boxes of the selected element (Tab, Shift+Tab, characters, Backspace); false when there are none or the
  /// key is not for them.
  pub fn element_key(&mut self, key: ToolKey) -> bool {
    self.element.as_mut().is_some_and(|entry| entry.numeric.key(key))
  }

  /// Escape clears what was typed in the boxes; false when nothing was typed.
  pub fn element_escape(&mut self) -> bool {
    self
      .element
      .as_mut()
      .is_some_and(|entry| super::draw::clear_typing(&mut entry.numeric))
  }

  /// The boxes as overlay items, next to the element.
  pub fn element_items(&self, document: &Document) -> Vec<OverlayItem> {
    let Some(entry) = self.element.as_ref() else {
      return Vec::new();
    };
    let (Some(live), Some((u, v))) = (live(&self.sketch, entry.target), anchor_of(&self.sketch, entry.target)) else {
      return Vec::new();
    };
    vec![OverlayItem::Fields {
      at: Anchor::Sketch {
        frame: self.frame,
        u,
        v,
      },
      boxes: entry.numeric.boxes(&live, document),
      cursor: self.blink,
    }]
  }

  /// Enter with something typed in the boxes changes the element as one undo step; false when nothing was typed (Enter then
  /// means what it did before).
  pub fn element_enter(&mut self, document: &Document, host: &mut dyn ToolHost) -> bool {
    let Some(entry) = self.element.clone().filter(|entry| entry.numeric.is_typing()) else {
      return false;
    };
    if entry.numeric.has_error(document) {
      host.report_error(&entry.numeric.first_error(document).unwrap_or_default());
      return true;
    }
    let backup = self.sketch.clone();
    match self.apply_element(&entry, document) {
      Ok(()) => {
        self.store_as(host, backup, "Sketch: Edit size".into());
        if let Some(entry) = self.element.as_mut() {
          entry.numeric.clear();
        }
      }
      Err(refusal) => {
        self.undo_attempt(backup);
        host.report_error(&refusal.message);
        self.notice = Some(refusal.message);
        self.touch_view();
      }
    }
    true
  }

  /// Changes the sketch for what was typed: dimensions get values (and keep an expression that was typed), a line is turned.
  fn apply_element(&mut self, entry: &ElementEntry, document: &Document) -> Result<(), Refusal> {
    let numeric = &entry.numeric;
    match entry.target {
      Target::Circle(circle) => self.apply_circle(circle, numeric, document),
      Target::Rectangle { horizontal, vertical } => {
        self.apply_length(horizontal, (0, numeric), document)?;
        self.apply_length(vertical, (1, numeric), document)
      }
      Target::Line(line) => {
        self.apply_length(line, (0, numeric), document)?;
        match typed_value(numeric, 1, document) {
          Some(angle) => set_angle(&mut self.sketch, line, angle),
          None => Ok(()),
        }
      }
    }
  }

  fn apply_circle(&mut self, circle: EntityId, numeric: &NumericInput, document: &Document) -> Result<(), Refusal> {
    let radius = numeric
      .value(0, document)
      .ok_or_else(|| Refusal::from("Type a radius.".to_string()))?;
    if radius < COLLAPSED {
      return Err(Refusal::from(
        "Conflict: this radius would collapse the circle to a point.".to_string(),
      ));
    }
    let diameter = numeric.source() == Some(1);
    let (id, same) = set_radius(&mut self.sketch, circle, radius, diameter)?;
    self.keep_expression(id, numeric, usize::from(diameter), same, document);
    Ok(())
  }

  /// The length of `line` from box `field` when something was typed there.
  fn apply_length(
    &mut self,
    line: EntityId,
    (field, numeric): (usize, &NumericInput),
    document: &Document,
  ) -> Result<(), Refusal> {
    let Some(value) = typed_value(numeric, field, document) else {
      return Ok(());
    };
    let id = set_length(&mut self.sketch, line, value.abs())?;
    self.keep_expression(id, numeric, field, true, document);
    Ok(())
  }

  /// The dimension keeps the text that was typed when it was an expression (`width / 2`) and says the same as the
  /// dimension (`same`), so a parameter that changes drives the sketch; else an old expression of it goes.
  fn keep_expression(
    &mut self,
    id: ConstraintId,
    numeric: &NumericInput,
    field: usize,
    same: bool,
    document: &Document,
  ) {
    match numeric.expression(field, document).filter(|_| same) {
      Some(text) => self.bindings.insert(id.index(), text),
      None => self.bindings.remove(&id.index()),
    };
  }
}
