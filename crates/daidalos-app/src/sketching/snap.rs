//! Snapping of the pointer in a sketch (pure): points of the sketch, centres, midpoints, intersections, points on
//! curves and the inferred horizontal or vertical alignment with a point come from `Sketch::snap`; the grid is the
//! fallback. The result says what the new point is bound to, so the tools can make the matching constraints.

use daidalos_sketch::{EntityId, EntityKind, Position, Sketch, SketchResult, SnapCandidate, SnapKind, SnapQuery};

use super::geom::Pt;
use super::grid::snap_to_grid;

/// What a snapped point is bound to.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
  /// Nothing: the pointer position.
  Free,
  /// A grid crossing.
  Grid,
  /// An existing point: the new geometry shares it (the coincident constraint is the shared point).
  Point(EntityId),
  /// On these curves (one, or two at an intersection): a coincident constraint with each.
  OnCurve(Vec<EntityId>),
  /// The middle of a line.
  Midpoint(EntityId),
  /// Level with and/or above or below other points: placement only, no constraint.
  Align {
    horizontal: Option<EntityId>,
    vertical: Option<EntityId>,
  },
}

/// A snapped position.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapped {
  pub point: Pt,
  pub target: Target,
  /// What the marker says: `Endpoint`, `Midpoint`, `Grid`, empty for none.
  pub label: &'static str,
}

impl Snapped {
  pub fn free(point: Pt) -> Self {
    Self {
      point,
      target: Target::Free,
      label: "",
    }
  }
}

/// What the snapping may use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapSettings {
  /// How far (mm) the pointer may be from a candidate.
  pub tolerance: f64,
  /// The grid spacing, when the grid snaps.
  pub grid: Option<f64>,
  /// The start of the line being drawn (perpendicular and tangent hints).
  pub from: Option<Pt>,
}

fn label_of(kind: SnapKind) -> &'static str {
  match kind {
    SnapKind::Endpoint => "Endpoint",
    SnapKind::Center => "Center",
    SnapKind::Midpoint => "Midpoint",
    SnapKind::Intersection => "Intersection",
    SnapKind::Perpendicular => "Perpendicular",
    SnapKind::Tangent => "Tangent",
    SnapKind::OnCurve => "On curve",
    SnapKind::AlignHorizontal | SnapKind::AlignVertical => "Aligned",
  }
}

fn is_line(sketch: &Sketch, id: EntityId) -> bool {
  sketch
    .entity(id)
    .is_ok_and(|entity| matches!(entity.kind, EntityKind::Line { .. }))
}

fn target_of(sketch: &Sketch, candidate: &SnapCandidate) -> Target {
  let first = candidate.entities.first().copied();
  match (candidate.kind, first) {
    (SnapKind::Endpoint | SnapKind::Center, Some(point)) => Target::Point(point),
    (SnapKind::Midpoint, Some(line)) if is_line(sketch, line) => Target::Midpoint(line),
    _ => Target::OnCurve(candidate.entities.clone()),
  }
}

fn is_alignment(kind: SnapKind) -> bool {
  matches!(kind, SnapKind::AlignHorizontal | SnapKind::AlignVertical)
}

/// The alignments combine: level with one point and above another gives the crossing of both lines.
fn aligned(cursor: Pt, candidates: &[SnapCandidate], grid: Option<f64>) -> Option<Snapped> {
  let horizontal = candidates.iter().find(|c| c.kind == SnapKind::AlignHorizontal);
  let vertical = candidates.iter().find(|c| c.kind == SnapKind::AlignVertical);
  if horizontal.is_none() && vertical.is_none() {
    return None;
  }
  let loose = grid.map_or(cursor, |spacing| snap_to_grid(cursor, spacing));
  let x = vertical.map_or(loose.0, |c| c.point.0);
  let y = horizontal.map_or(loose.1, |c| c.point.1);
  Some(Snapped {
    point: (x, y),
    target: Target::Align {
      horizontal: horizontal.and_then(|c| c.entities.first().copied()),
      vertical: vertical.and_then(|c| c.entities.first().copied()),
    },
    label: "Aligned",
  })
}

/// Where the pointer at `cursor` snaps to.
pub fn resolve(sketch: &Sketch, cursor: Pt, settings: &SnapSettings) -> Snapped {
  let query = SnapQuery {
    cursor,
    tolerance: settings.tolerance,
    from: settings.from,
  };
  let candidates = sketch.snap(&query).unwrap_or_default();
  if let Some(best) = candidates.iter().find(|c| !is_alignment(c.kind)) {
    return Snapped {
      point: best.point,
      target: target_of(sketch, best),
      label: label_of(best.kind),
    };
  }
  if let Some(found) = aligned(cursor, &candidates, settings.grid) {
    return found;
  }
  match settings.grid {
    Some(spacing) => Snapped {
      point: snap_to_grid(cursor, spacing),
      target: Target::Grid,
      label: "Grid",
    },
    None => Snapped::free(cursor),
  }
}

/// Makes the point a snapped position stands for: the existing point, or a new one with the constraints that bind it.
pub fn realize(sketch: &mut Sketch, snapped: &Snapped) -> SketchResult<EntityId> {
  if let Target::Point(point) = snapped.target {
    return Ok(point);
  }
  let point = sketch.add_point(snapped.point.0, snapped.point.1)?;
  match &snapped.target {
    Target::OnCurve(curves) => {
      for curve in curves {
        sketch.add_constraint(Position::Coincident { a: point, b: *curve })?;
      }
    }
    Target::Midpoint(line) => {
      sketch.add_constraint(Position::Midpoint { point, line: *line })?;
    }
    _ => {}
  }
  Ok(point)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn sketch() -> (Sketch, EntityId, EntityId, EntityId) {
    let mut sketch = Sketch::new();
    let a = sketch.add_point(0.0, 0.0).unwrap();
    let b = sketch.add_point(10.0, 0.0).unwrap();
    let line = sketch.add_line(a, b).unwrap();
    (sketch, a, b, line)
  }

  fn settings(grid: Option<f64>) -> SnapSettings {
    SnapSettings {
      tolerance: 0.5,
      grid,
      from: None,
    }
  }

  #[test]
  fn endpoints_win_over_the_curve_and_share_the_existing_point() {
    let (mut sketch, a, _, _) = sketch();
    let snapped = resolve(&sketch, (0.2, 0.1), &settings(None));
    assert_eq!((snapped.point, snapped.label), ((0.0, 0.0), "Endpoint"));
    assert_eq!(snapped.target, Target::Point(a));
    let before = sketch.entity_count();
    assert_eq!(realize(&mut sketch, &snapped).unwrap(), a);
    assert_eq!(sketch.entity_count(), before);
  }

  #[test]
  fn the_middle_of_a_line_makes_a_point_with_a_midpoint_constraint() {
    let (mut sketch, _, _, line) = sketch();
    let snapped = resolve(&sketch, (5.1, 0.2), &settings(None));
    assert_eq!(snapped.target, Target::Midpoint(line));
    let point = realize(&mut sketch, &snapped).unwrap();
    assert_eq!(sketch.point(point).unwrap(), (5.0, 0.0));
    assert!(sketch.constraints().any(|(_, c)| matches!(
      c,
      daidalos_sketch::Constraint::Position(Position::Midpoint { point: p, line: l }) if *p == point && *l == line
    )));
  }

  #[test]
  fn a_point_on_a_curve_is_bound_with_a_coincident_constraint() {
    let (mut sketch, _, _, line) = sketch();
    let snapped = resolve(&sketch, (2.0, 0.3), &settings(None));
    assert_eq!((snapped.label, snapped.point), ("On curve", (2.0, 0.0)));
    assert_eq!(snapped.target, Target::OnCurve(vec![line]));
    let point = realize(&mut sketch, &snapped).unwrap();
    assert!(sketch.constraints().any(|(_, c)| matches!(
      c,
      daidalos_sketch::Constraint::Position(Position::Coincident { a, b }) if *a == point && *b == line
    )));
  }

  #[test]
  fn the_pointer_aligns_with_points_horizontally_and_vertically_and_both_combine() {
    let (sketch, a, b, _) = sketch();
    let level = resolve(&sketch, (20.0, 0.2), &settings(None));
    assert_eq!(level.point, (20.0, 0.0));
    assert!(matches!(
      level.target,
      Target::Align {
        horizontal: Some(_),
        vertical: None
      }
    ));
    let mut other = sketch.clone();
    let c = other.add_point(30.0, 20.0).unwrap();
    let both = resolve(&other, (30.2, 0.3), &settings(None));
    assert_eq!(both.point, (30.0, 0.0));
    assert!(matches!(
      both.target,
      Target::Align { horizontal: Some(h), vertical: Some(v) } if (h == a || h == b) && v == c
    ));
  }

  #[test]
  fn the_grid_is_the_fallback_and_free_when_it_is_off() {
    let (sketch, ..) = sketch();
    let on_grid = resolve(&sketch, (23.4, 41.2), &settings(Some(2.0)));
    assert_eq!(
      (on_grid.point, on_grid.target.clone(), on_grid.label),
      ((24.0, 42.0), Target::Grid, "Grid")
    );
    let free = resolve(&sketch, (23.4, 41.2), &settings(None));
    assert_eq!(free, Snapped::free((23.4, 41.2)));
  }

  #[test]
  fn an_alignment_keeps_the_other_coordinate_on_the_grid() {
    let (sketch, ..) = sketch();
    let level = resolve(&sketch, (23.4, 0.2), &settings(Some(2.0)));
    assert_eq!(level.point, (24.0, 0.0));
  }

  #[test]
  fn intersections_bind_to_both_curves() {
    let (mut sketch, ..) = sketch();
    let (c, d) = (
      sketch.add_point(3.0, -2.0).unwrap(),
      sketch.add_point(3.0, 8.0).unwrap(),
    );
    let cross = sketch.add_line(c, d).unwrap();
    let snapped = resolve(&sketch, (3.1, 0.1), &settings(None));
    assert_eq!(snapped.label, "Intersection");
    let Target::OnCurve(curves) = &snapped.target else {
      panic!("{snapped:?}");
    };
    assert_eq!(curves.len(), 2);
    assert!(curves.contains(&cross));
  }
}
