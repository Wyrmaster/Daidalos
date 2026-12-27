//! Dragging geometry in select mode (T-36, pure): the pointer pulls a point (or both ends of a line, or the centre of a
//! circle) and the solver keeps the constraints satisfied, live; the sketch is stored when the button is released.

use std::time::Duration;

use daidalos_sketch::{EntityId, EntityKind, Sketch, SolveOptions, SolveStatus};

use super::geom::{Pt, add, sub};

/// The time one pointer move may spend in the solver: the pointer keeps up, and a solve that runs out of time leaves the
/// best state it found (the release solves again with the full budget).
pub const MOVE_BUDGET: Duration = Duration::from_millis(50);

/// A drag in progress.
pub struct Grab {
  /// The points that are pulled with where they were when the drag began.
  points: Vec<(EntityId, Pt)>,
  /// Where the pointer was when the drag began.
  from: Pt,
  /// The sketch as it was; the drag goes back to it when it cannot be stored.
  pub backup: Sketch,
  /// The pointer has moved the geometry.
  pub moved: bool,
  /// The last step could not satisfy the constraints (the sketch is drawn in red meanwhile).
  pub conflict: bool,
  /// The entity that was grabbed.
  pub entity: EntityId,
}

/// The points that move when `entity` is dragged: a point itself, the ends of a line, the centre of a circle, arc or ellipse.
fn grab_points(sketch: &Sketch, entity: EntityId) -> Vec<EntityId> {
  match sketch.entity(entity).map(|found| &found.kind) {
    Ok(EntityKind::Point { .. }) => vec![entity],
    Ok(EntityKind::Line { a, b }) => vec![*a, *b],
    Ok(EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. } | EntityKind::Ellipse { center, .. }) => {
      vec![*center]
    }
    _ => Vec::new(),
  }
}

impl Grab {
  /// Grabs `entity` at `from`; `None` for what cannot be dragged (a spline).
  pub fn begin(sketch: &Sketch, entity: EntityId, from: Pt) -> Option<Self> {
    let points: Vec<(EntityId, Pt)> = grab_points(sketch, entity)
      .into_iter()
      .filter_map(|id| Some((id, sketch.point(id).ok()?)))
      .collect();
    (!points.is_empty()).then(|| Self {
      points,
      from,
      backup: sketch.clone(),
      moved: false,
      conflict: false,
      entity,
    })
  }

  /// The grabbed entity and the points that are pulled.
  pub fn touched(&self) -> Vec<EntityId> {
    std::iter::once(self.entity)
      .chain(self.points.iter().map(|(id, _)| *id))
      .collect()
  }

  /// Pulls the grabbed points to follow the pointer at `p`.
  pub fn to(&mut self, sketch: &mut Sketch, p: Pt) {
    let delta = sub(p, self.from);
    let options = SolveOptions {
      time_limit: Some(MOVE_BUDGET),
      ..SolveOptions::default()
    };
    self.conflict = false;
    for (id, start) in &self.points {
      let target = add(*start, delta);
      let report = sketch.drag(*id, target, &options);
      match report {
        // A point without constraints is in no cluster and follows the pointer directly.
        Ok(report) if report.clusters.is_empty() => {
          let _ = sketch.set_point(*id, target.0, target.1);
        }
        Ok(report) => self.conflict |= matches!(report.status, SolveStatus::Stalled | SolveStatus::MaxIterations),
        Err(_) => self.conflict = true,
      }
    }
    self.moved = true;
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_sketch::{Dimension, Orientation, Position};

  fn close(a: Pt, b: Pt) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
  }

  /// A horizontal line of length 10.
  fn constrained() -> (Sketch, EntityId, EntityId) {
    let mut sketch = Sketch::new();
    let (a, b) = (
      sketch.add_point(0.0, 0.0).unwrap(),
      sketch.add_point(10.0, 0.0).unwrap(),
    );
    let line = sketch.add_line(a, b).unwrap();
    sketch
      .add_constraint(Orientation::Horizontal { a: line, b: None })
      .unwrap();
    sketch.add_constraint(Dimension::Length { line, value: 10.0 }).unwrap();
    (sketch, a, b)
  }

  #[test]
  fn a_free_point_follows_the_pointer() {
    let mut sketch = Sketch::new();
    let free = sketch.add_point(1.0, 1.0).unwrap();
    let mut grab = Grab::begin(&sketch, free, (1.0, 1.0)).unwrap();
    grab.to(&mut sketch, (4.0, 7.0));
    assert!(close(sketch.point(free).unwrap(), (4.0, 7.0)));
    assert!(grab.moved && !grab.conflict);
    assert_eq!(
      grab.backup.point(free).unwrap(),
      (1.0, 1.0),
      "the backup keeps the start"
    );
  }

  #[test]
  fn the_constraints_keep_holding_while_a_point_of_a_constrained_line_is_dragged() {
    let (mut sketch, a, b) = constrained();
    let mut grab = Grab::begin(&sketch, b, (10.0, 0.0)).unwrap();
    grab.to(&mut sketch, (5.0, 8.0));
    assert!(sketch.max_residual() < 1e-6, "{}", sketch.max_residual());
    let (pa, pb) = (sketch.point(a).unwrap(), sketch.point(b).unwrap());
    assert!((pa.1 - pb.1).abs() < 1e-6, "still horizontal");
    assert!(((pb.0 - pa.0).hypot(pb.1 - pa.1) - 10.0).abs() < 1e-6, "still 10 long");
    assert!(pb.1 > 4.0, "and it went towards the pointer: {pb:?}");
    assert!(!grab.conflict);
  }

  #[test]
  fn a_pinned_point_stays() {
    let (mut sketch, a, _) = constrained();
    sketch
      .add_constraint(Position::Fix {
        point: a,
        x: 0.0,
        y: 0.0,
      })
      .unwrap();
    let mut grab = Grab::begin(&sketch, a, (0.0, 0.0)).unwrap();
    grab.to(&mut sketch, (5.0, 5.0));
    assert!(close(sketch.point(a).unwrap(), (0.0, 0.0)));
  }

  #[test]
  fn a_line_is_dragged_by_both_ends() {
    let mut sketch = Sketch::new();
    let (p, q) = (sketch.add_point(0.0, 0.0).unwrap(), sketch.add_point(4.0, 0.0).unwrap());
    let segment = sketch.add_line(p, q).unwrap();
    let mut grab = Grab::begin(&sketch, segment, (2.0, 0.0)).unwrap();
    grab.to(&mut sketch, (3.0, 5.0));
    assert!(close(sketch.point(p).unwrap(), (1.0, 5.0)) && close(sketch.point(q).unwrap(), (5.0, 5.0)));
  }

  #[test]
  fn a_circle_is_dragged_by_its_centre_and_a_spline_cannot_be_grabbed() {
    let mut sketch = Sketch::new();
    let centre = sketch.add_point(0.0, 0.0).unwrap();
    let circle = sketch.add_circle(centre, 3.0).unwrap();
    let mut grab = Grab::begin(&sketch, circle, (3.0, 0.0)).unwrap();
    grab.to(&mut sketch, (5.0, 2.0));
    assert!(close(sketch.point(centre).unwrap(), (2.0, 2.0)));
    let (a, b) = (
      sketch.add_point(9.0, 9.0).unwrap(),
      sketch.add_point(12.0, 9.0).unwrap(),
    );
    let spline = sketch.add_spline(daidalos_sketch::SplineKind::Fit, &[a, b], 1).unwrap();
    assert!(Grab::begin(&sketch, spline, (9.0, 9.0)).is_none());
  }
}
