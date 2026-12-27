//! Which entity of a sketch is under the pointer (pure): points win over curves, then the nearest curve within the
//! tolerance.

use daidalos_sketch::{EntityId, EntityKind, Sketch};

use super::geom::{Pt, entity_distance};

pub fn nearest(sketch: &Sketch, p: Pt, tolerance: f64) -> Option<EntityId> {
  nearest_of(sketch, p, tolerance, true)
}

/// Like `nearest`; `points` says whether points can be found (a tool that needs lines only leaves them out).
pub fn nearest_of(sketch: &Sketch, p: Pt, tolerance: f64, points: bool) -> Option<EntityId> {
  let mut best: Option<(bool, f64, EntityId)> = None;
  for (id, entity) in sketch.entities() {
    let is_point = matches!(entity.kind, EntityKind::Point { .. });
    let distance = entity_distance(sketch, id, p);
    if distance > tolerance || (is_point && !points) {
      continue;
    }
    let better = best.is_none_or(|(was_point, was, _)| match (is_point, was_point) {
      (true, false) => true,
      (false, true) => false,
      _ => distance < was,
    });
    if better {
      best = Some((is_point, distance, id));
    }
  }
  best.map(|(_, _, id)| id)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_point_wins_over_a_line_through_it_and_the_nearest_curve_wins_otherwise() {
    let mut sketch = Sketch::new();
    let (a, b) = (
      sketch.add_point(0.0, 0.0).unwrap(),
      sketch.add_point(10.0, 0.0).unwrap(),
    );
    let line = sketch.add_line(a, b).unwrap();
    let center = sketch.add_point(5.0, 10.0).unwrap();
    let circle = sketch.add_circle(center, 3.0).unwrap();
    assert_eq!(nearest(&sketch, (0.2, 0.1), 0.5), Some(a));
    assert_eq!(nearest(&sketch, (5.0, 0.2), 0.5), Some(line));
    assert_eq!(nearest(&sketch, (5.0, 6.8), 0.5), Some(circle));
    assert_eq!(nearest(&sketch, (20.0, 20.0), 0.5), None);
  }
}
