//! The constraint glyphs (T-36, pure): where each constraint puts its symbol, how glyphs that share a place are spread, and
//! the overlay items with the state colours.

use std::collections::HashMap;

use daidalos_sketch::{Constraint, ConstraintId, EntityId, EntityKind, Orientation, Position, Sketch};

use glam::Vec2;

use super::geom::{Pt, add, dot, scale, sub, unit};
use crate::tools::overlay::{Anchor, GlyphKind, OverlayItem, SketchFrame, Stroke};

/// How far glyphs that share a place are apart, and how far above the geometry they sit (pixels).
const SPREAD: f32 = 17.0;
const RISE: f32 = -15.0;
/// A glyph is hit within this many pixels of its centre.
const HIT: f64 = 11.0;

/// One glyph of a constraint.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
  pub constraint: ConstraintId,
  pub glyph: GlyphKind,
  /// The point of the sketch it belongs to, and the pixels it is moved from there (x right, y down).
  pub at: Pt,
  pub offset: (f32, f32),
}

fn centre_of(sketch: &Sketch, id: EntityId) -> Option<Pt> {
  match sketch.entity(id).map(|entity| &entity.kind) {
    Ok(EntityKind::Point { .. }) => sketch.point(id).ok(),
    Ok(EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. } | EntityKind::Ellipse { center, .. }) => {
      sketch.point(*center).ok()
    }
    Ok(EntityKind::Line { .. }) => line_middle(sketch, id),
    _ => None,
  }
}

fn line_middle(sketch: &Sketch, id: EntityId) -> Option<Pt> {
  let (a, b) = super::dimension::plan::line_ends(sketch, id)?;
  Some(scale(add(a, b), 0.5))
}

/// A point on a circle or arc, 45 degrees from its centre.
fn on_round(sketch: &Sketch, id: EntityId) -> Option<Pt> {
  let center = centre_of(sketch, id)?;
  let radius = sketch.radius(id).ok()?;
  Some(add(center, scale((0.5_f64.sqrt(), 0.5_f64.sqrt()), radius)))
}

/// A place on any entity a glyph can stand: a line's middle, a round's point at 45 degrees, a point itself.
fn on_entity(sketch: &Sketch, id: EntityId) -> Option<Pt> {
  match sketch.entity(id).map(|entity| &entity.kind) {
    Ok(EntityKind::Circle { .. } | EntityKind::Arc { .. }) => on_round(sketch, id),
    _ => centre_of(sketch, id),
  }
}

/// The foot of the centre of `round` on `line`.
fn foot(sketch: &Sketch, line: EntityId, round: EntityId) -> Option<Pt> {
  let center = centre_of(sketch, round)?;
  let (p, q) = super::dimension::plan::line_ends(sketch, line)?;
  let u = unit(sub(q, p));
  Some(add(p, scale(u, dot(sub(center, p), u))))
}

fn is_line(sketch: &Sketch, id: EntityId) -> bool {
  matches!(
    sketch.entity(id).map(|entity| &entity.kind),
    Ok(EntityKind::Line { .. })
  )
}

/// Where a line and a circle or two circles touch: the foot of the centre on the line, or the point of the first circle
/// towards the second.
fn touch(sketch: &Sketch, a: EntityId, b: EntityId) -> Option<Pt> {
  if is_line(sketch, a) {
    return foot(sketch, a, b);
  }
  if is_line(sketch, b) {
    return foot(sketch, b, a);
  }
  let first = centre_of(sketch, a)?;
  let towards = unit(sub(centre_of(sketch, b)?, first));
  Some(add(first, scale(towards, sketch.radius(a).ok()?)))
}

fn orientation_spots(sketch: &Sketch, orientation: &Orientation) -> Vec<(GlyphKind, Option<Pt>)> {
  match *orientation {
    Orientation::Horizontal { a, b } | Orientation::Vertical { a, b } => {
      let at = match b {
        Some(b) => centre_of(sketch, a)
          .zip(centre_of(sketch, b))
          .map(|(p, q)| scale(add(p, q), 0.5)),
        None => centre_of(sketch, a),
      };
      let glyph = if matches!(orientation, Orientation::Horizontal { .. }) {
        GlyphKind::Horizontal
      } else {
        GlyphKind::Vertical
      };
      vec![(glyph, at)]
    }
    Orientation::Parallel { a, b } => both(sketch, GlyphKind::Parallel, a, b),
    Orientation::Perpendicular { a, b } => both(sketch, GlyphKind::Perpendicular, a, b),
    Orientation::Equal { a, b } => both(sketch, GlyphKind::Equal, a, b),
    Orientation::Tangent { a, b } => vec![(GlyphKind::Tangent, touch(sketch, a, b))],
  }
}

fn both(sketch: &Sketch, glyph: GlyphKind, a: EntityId, b: EntityId) -> Vec<(GlyphKind, Option<Pt>)> {
  vec![(glyph, on_entity(sketch, a)), (glyph, on_entity(sketch, b))]
}

fn position_spots(sketch: &Sketch, position: &Position) -> Vec<(GlyphKind, Option<Pt>)> {
  match *position {
    Position::Coincident { a, .. } => vec![(GlyphKind::Coincident, centre_of(sketch, a))],
    Position::Concentric { a, .. } => vec![(GlyphKind::Concentric, centre_of(sketch, a))],
    Position::Midpoint { point, .. } => vec![(GlyphKind::Midpoint, centre_of(sketch, point))],
    Position::Symmetric { a, b, .. } => {
      let at = centre_of(sketch, a)
        .zip(centre_of(sketch, b))
        .map(|(p, q)| scale(add(p, q), 0.5));
      vec![(GlyphKind::Symmetric, at)]
    }
    Position::Fix { point, .. } => vec![(GlyphKind::Fix, centre_of(sketch, point))],
    Position::ArcEnds { .. } => Vec::new(),
  }
}

/// The symbols of a constraint with the places they belong to (a dimension has none: it draws its own lines).
fn spots(sketch: &Sketch, constraint: &Constraint) -> Vec<(GlyphKind, Option<Pt>)> {
  match constraint {
    Constraint::Position(position) => position_spots(sketch, position),
    Constraint::Orientation(orientation) => orientation_spots(sketch, orientation),
    Constraint::Dimension(_) => Vec::new(),
  }
}

fn key_of(p: Pt) -> (i64, i64) {
  ((p.0 * 1000.0).round() as i64, (p.1 * 1000.0).round() as i64)
}

/// Every glyph of the sketch with its place; glyphs on the same spot are spread side by side.
pub fn place_glyphs(sketch: &Sketch) -> Vec<Placed> {
  let mut placed: Vec<Placed> = sketch
    .constraints()
    .flat_map(|(id, constraint)| {
      spots(sketch, constraint).into_iter().filter_map(move |(glyph, at)| {
        at.map(|at| Placed {
          constraint: id,
          glyph,
          at,
          offset: (0.0, RISE),
        })
      })
    })
    .collect();
  let mut groups: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
  for (index, glyph) in placed.iter().enumerate() {
    groups.entry(key_of(glyph.at)).or_default().push(index);
  }
  for members in groups.values() {
    let centre = (members.len() as f32 - 1.0) / 2.0;
    for (slot, index) in members.iter().enumerate() {
      placed[*index].offset.0 = (slot as f32 - centre) * SPREAD;
    }
  }
  placed
}

/// The constraint whose glyph is nearest to `pixel` within a few pixels. A glyph is on the screen where its place projects
/// to, moved by its pixel offset, so this holds in a tilted, orbited or mirrored view as well.
pub fn nearest(glyphs: &[Placed], pixel: Vec2, project: &dyn Fn(Pt) -> Option<Vec2>) -> Option<ConstraintId> {
  glyphs
    .iter()
    .filter_map(|glyph| {
      let centre = project(glyph.at)? + Vec2::new(glyph.offset.0, glyph.offset.1);
      Some((f64::from(centre.distance(pixel)), glyph.constraint))
    })
    .filter(|(distance, _)| *distance <= HIT)
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, id)| id)
}

/// How the glyph of a constraint is drawn.
pub struct GlyphMarks<'a> {
  pub selected: &'a [ConstraintId],
  pub hover: Option<ConstraintId>,
  /// The constraints that conflict or are redundant, with their stroke.
  pub issues: &'a HashMap<ConstraintId, Stroke>,
}

impl GlyphMarks<'_> {
  pub fn stroke(&self, id: ConstraintId) -> Stroke {
    if self.selected.contains(&id) {
      Stroke::Selected
    } else if self.hover == Some(id) {
      Stroke::Hover
    } else {
      self.issues.get(&id).copied().unwrap_or(Stroke::Dimension)
    }
  }
}

pub fn glyph_items(glyphs: &[Placed], frame: SketchFrame, marks: &GlyphMarks) -> Vec<OverlayItem> {
  glyphs
    .iter()
    .map(|glyph| OverlayItem::Glyph {
      at: Anchor::Sketch {
        frame,
        u: glyph.at.0,
        v: glyph.at.1,
      },
      glyph: glyph.glyph,
      offset: glyph.offset,
      stroke: marks.stroke(glyph.constraint),
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_kernel::Plane;
  use daidalos_sketch::{Dimension, Orientation, Position};

  use crate::sketching::geom::distance;

  fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
  }

  struct Scene {
    sketch: Sketch,
    lines: [EntityId; 2],
    circle: EntityId,
    middle: EntityId,
  }

  fn scene() -> Scene {
    let mut sketch = Sketch::new();
    let p: Vec<EntityId> = [(0.0, 0.0), (10.0, 0.0), (0.0, 6.0), (10.0, 8.0), (5.0, 0.0)]
      .iter()
      .map(|c| sketch.add_point(c.0, c.1).unwrap())
      .collect();
    let l1 = sketch.add_line(p[0], p[1]).unwrap();
    let l2 = sketch.add_line(p[2], p[3]).unwrap();
    let centre = sketch.add_point(20.0, 0.0).unwrap();
    let circle = sketch.add_circle(centre, 4.0).unwrap();
    Scene {
      sketch,
      lines: [l1, l2],
      circle,
      middle: p[4],
    }
  }

  fn only(sketch: &Sketch) -> Vec<Placed> {
    place_glyphs(sketch)
  }

  #[test]
  fn a_horizontal_line_has_its_glyph_above_the_middle_of_the_line() {
    let mut s = scene();
    s.sketch
      .add_constraint(Orientation::Horizontal { a: s.lines[0], b: None })
      .unwrap();
    let placed = only(&s.sketch);
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].glyph, GlyphKind::Horizontal);
    assert!(near(placed[0].at.0, 5.0) && near(placed[0].at.1, 0.0));
    assert_eq!(placed[0].offset, (0.0, RISE));
  }

  #[test]
  fn parallel_perpendicular_and_equal_put_a_glyph_on_each_of_their_lines() {
    let mut s = scene();
    s.sketch
      .add_constraint(Orientation::Parallel {
        a: s.lines[0],
        b: s.lines[1],
      })
      .unwrap();
    let placed = only(&s.sketch);
    assert_eq!(placed.len(), 2);
    assert!(
      near(placed[1].at.0, 5.0) && near(placed[1].at.1, 7.0),
      "the middle of the second line"
    );
    assert!(placed.iter().all(|glyph| glyph.glyph == GlyphKind::Parallel));
  }

  #[test]
  fn glyphs_on_the_same_spot_are_spread_side_by_side_and_centred() {
    let mut s = scene();
    s.sketch
      .add_constraint(Orientation::Horizontal { a: s.lines[0], b: None })
      .unwrap();
    s.sketch
      .add_constraint(Position::Midpoint {
        point: s.middle,
        line: s.lines[0],
      })
      .unwrap();
    let placed = only(&s.sketch);
    assert_eq!(placed.len(), 2);
    assert!(near(f64::from(placed[0].offset.0), -f64::from(SPREAD) / 2.0));
    assert!(near(f64::from(placed[1].offset.0), f64::from(SPREAD) / 2.0));
    assert!(near(
      f64::from(placed[1].offset.0 - placed[0].offset.0),
      f64::from(SPREAD)
    ));
  }

  #[test]
  fn tangent_coincident_fix_symmetric_and_concentric_have_their_places() {
    let mut s = scene();
    let free = s.sketch.add_point(1.0, 3.0).unwrap();
    let cases: Vec<(Constraint, GlyphKind, Pt)> = vec![
      (
        Orientation::Tangent {
          a: s.lines[0],
          b: s.circle,
        }
        .into(),
        GlyphKind::Tangent,
        (20.0, 0.0),
      ),
      (
        Position::Coincident { a: free, b: s.lines[1] }.into(),
        GlyphKind::Coincident,
        (1.0, 3.0),
      ),
      (
        Position::Fix {
          point: free,
          x: 1.0,
          y: 3.0,
        }
        .into(),
        GlyphKind::Fix,
        (1.0, 3.0),
      ),
      (
        Position::Concentric { a: s.circle, b: free }.into(),
        GlyphKind::Concentric,
        (20.0, 0.0),
      ),
    ];
    for (constraint, glyph, at) in cases {
      let mut sketch = s.sketch.clone();
      sketch.add_constraint(constraint).unwrap();
      let placed = only(&sketch);
      assert_eq!(placed.len(), 1, "{glyph:?}");
      assert_eq!(placed[0].glyph, glyph);
      assert!(distance(placed[0].at, at) < 1e-9, "{glyph:?} at {:?}", placed[0].at);
    }
  }

  #[test]
  fn symmetric_is_in_the_middle_of_its_two_points_and_equal_circles_use_the_circle() {
    let mut s = scene();
    let (a, b) = (
      s.sketch.add_point(2.0, 10.0).unwrap(),
      s.sketch.add_point(8.0, 10.0).unwrap(),
    );
    let axis = s.lines[0];
    s.sketch.add_constraint(Position::Symmetric { a, b, axis }).unwrap();
    let placed = only(&s.sketch);
    assert!(distance(placed[0].at, (5.0, 10.0)) < 1e-9);
    let other = {
      let centre = s.sketch.add_point(40.0, 0.0).unwrap();
      s.sketch.add_circle(centre, 2.0).unwrap()
    };
    s.sketch
      .add_constraint(Orientation::Equal { a: s.circle, b: other })
      .unwrap();
    let equal: Vec<Pt> = only(&s.sketch)
      .iter()
      .filter(|glyph| glyph.glyph == GlyphKind::Equal)
      .map(|glyph| glyph.at)
      .collect();
    assert_eq!(equal.len(), 2);
    let on_first = distance(equal[0], (20.0, 0.0));
    assert!(near(on_first, 4.0), "on the circle, not at its centre: {on_first}");
  }

  #[test]
  fn dimensions_and_the_internal_arc_constraint_have_no_glyph() {
    let mut s = scene();
    s.sketch
      .add_constraint(Dimension::Length {
        line: s.lines[0],
        value: 10.0,
      })
      .unwrap();
    let (c, a, b) = (
      s.sketch.add_point(30.0, 30.0).unwrap(),
      s.sketch.add_point(33.0, 30.0).unwrap(),
      s.sketch.add_point(30.0, 33.0).unwrap(),
    );
    s.sketch.add_arc(c, a, b).unwrap();
    assert!(only(&s.sketch).is_empty());
  }

  #[test]
  fn the_nearest_glyph_within_eleven_pixels_is_hit() {
    let mut s = scene();
    let id = s
      .sketch
      .add_constraint(Orientation::Horizontal { a: s.lines[0], b: None })
      .unwrap();
    let placed = only(&s.sketch);
    let project = |p: Pt| Some(Vec2::new(p.0 as f32 * 10.0, -p.1 as f32 * 10.0));
    // The glyph is 15 pixels above the middle of the line (5, 0), which is at pixel (50, 0).
    let glyph = Vec2::new(50.0, -15.0);
    assert_eq!(nearest(&placed, glyph + Vec2::new(10.0, 0.0), &project), Some(id));
    assert_eq!(nearest(&placed, glyph + Vec2::new(13.0, 0.0), &project), None);
    assert_eq!(
      nearest(&placed, Vec2::new(50.0, 0.0), &project),
      None,
      "the line itself is no glyph"
    );
    let mirrored = |p: Pt| Some(Vec2::new(-p.0 as f32 * 10.0, -p.1 as f32 * 10.0));
    assert_eq!(
      nearest(&placed, Vec2::new(-50.0, -15.0), &mirrored),
      Some(id),
      "a mirrored view moves the glyph with the geometry"
    );
    let tilted = |p: Pt| Some(Vec2::new((p.0 + p.1 * 0.5) as f32 * 10.0, -p.1 as f32 * 4.0));
    assert_eq!(nearest(&placed, Vec2::new(50.0, -15.0), &tilted), Some(id));
  }

  #[test]
  fn the_stroke_of_a_glyph_is_selected_then_hover_then_its_issue_then_plain() {
    let issues: HashMap<ConstraintId, Stroke> = HashMap::new();
    let mut s = scene();
    let id = s
      .sketch
      .add_constraint(Orientation::Horizontal { a: s.lines[0], b: None })
      .unwrap();
    let mut marks = GlyphMarks {
      selected: &[],
      hover: None,
      issues: &issues,
    };
    assert_eq!(marks.stroke(id), Stroke::Dimension);
    marks.hover = Some(id);
    assert_eq!(marks.stroke(id), Stroke::Hover);
    let both = [id];
    marks.selected = &both;
    assert_eq!(marks.stroke(id), Stroke::Selected);
    let conflicting: HashMap<ConstraintId, Stroke> = [(id, Stroke::Conflict)].into();
    let marks = GlyphMarks {
      selected: &[],
      hover: None,
      issues: &conflicting,
    };
    assert_eq!(marks.stroke(id), Stroke::Conflict);
    let frame = SketchFrame::from_plane(&Plane::XY);
    let items = glyph_items(&only(&s.sketch), frame, &marks);
    assert!(matches!(
      items[0],
      OverlayItem::Glyph {
        glyph: GlyphKind::Horizontal,
        stroke: Stroke::Conflict,
        ..
      }
    ));
  }
}
