//! A sketch as overlay items (pure): curves as polylines in the sketch plane, construction geometry dashed, selected
//! and hovered entities highlighted, profiles as translucent fills, the grid.

use std::collections::HashMap;

use daidalos_sketch::{EntityId, EntityKind, EntityState, Profile, ProfileLoop, ProfileShape, Sketch};

use super::geom::{Pt, arc_points, sample};
use super::status::state_stroke;
use crate::tools::overlay::{Anchor, OverlayItem, SketchFrame, Stroke};

/// What is highlighted in the sketch.
#[derive(Default)]
pub struct Marks<'a> {
  pub selected: &'a [EntityId],
  pub hover: Option<EntityId>,
  /// Entities that belong to the constraint under the pointer or selected.
  pub highlight: &'a [EntityId],
  /// The constraint state of every entity (the sketch being edited); fully constrained ones are green, conflicting red.
  pub states: Option<&'a HashMap<EntityId, EntityState>>,
}

fn stroke_of(id: EntityId, construction: bool, active: bool, marks: &Marks) -> Stroke {
  let state = marks
    .states
    .and_then(|states| states.get(&id))
    .and_then(|s| state_stroke(*s));
  if marks.selected.contains(&id) {
    Stroke::Selected
  } else if marks.hover == Some(id) || marks.highlight.contains(&id) {
    Stroke::Hover
  } else if state == Some(Stroke::Conflict) {
    Stroke::Conflict
  } else if construction {
    Stroke::Construction
  } else if let (true, Some(stroke)) = (active, state) {
    stroke
  } else if active {
    Stroke::Active
  } else {
    Stroke::Sketch
  }
}

/// The curves of the sketch; the active sketch also shows its points.
pub fn sketch_items(sketch: &Sketch, frame: SketchFrame, active: bool, marks: &Marks) -> Vec<OverlayItem> {
  let mut items = Vec::new();
  for (id, entity) in sketch.entities() {
    let stroke = stroke_of(id, entity.construction, active, marks);
    if let EntityKind::Point { .. } = entity.kind {
      let marked = matches!(stroke, Stroke::Selected | Stroke::Hover);
      if (active || marked)
        && let Ok((u, v)) = sketch.point(id)
      {
        items.push(OverlayItem::Point {
          at: Anchor::Sketch { frame, u, v },
          stroke,
        });
      }
      continue;
    }
    let points = sample(sketch, id);
    if points.len() >= 2 {
      items.push(OverlayItem::Curve { frame, points, stroke });
    }
  }
  items
}

/// The points of a loop, each curve in the loop's direction.
pub fn loop_points(loop_: &ProfileLoop) -> Vec<Pt> {
  let mut points = Vec::new();
  for curve in &loop_.curves {
    let mut piece = match curve.shape {
      ProfileShape::Line { start, end } => vec![start, end],
      ProfileShape::Arc {
        center,
        radius,
        start_angle,
        sweep,
      } => arc_points(center, radius, start_angle, sweep),
    };
    piece.pop();
    points.append(&mut piece);
  }
  points
}

/// One translucent fill per profile (an outer loop with its holes; the even-odd rule makes the holes). The selected
/// profiles (by id) and the hovered one are drawn stronger.
pub fn profile_fills(
  profiles: &[Profile],
  frame: SketchFrame,
  selected: &[u64],
  hover: Option<u64>,
) -> Vec<OverlayItem> {
  profiles
    .iter()
    .map(|profile| {
      let id = profile.id.value();
      let stroke = if selected.contains(&id) {
        Stroke::Selected
      } else if hover == Some(id) {
        Stroke::Hover
      } else {
        Stroke::Normal
      };
      OverlayItem::Fill {
        frame,
        rings: std::iter::once(&profile.outer)
          .chain(&profile.holes)
          .map(loop_points)
          .collect(),
        stroke,
      }
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_kernel::Plane;
  use daidalos_sketch::ProfileOptions;

  fn frame() -> SketchFrame {
    SketchFrame::from_plane(&Plane::XY)
  }

  fn square_with_hole() -> Sketch {
    let mut sketch = Sketch::new();
    let corners: Vec<EntityId> = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
      .iter()
      .map(|c| sketch.add_point(c.0, c.1).unwrap())
      .collect();
    for index in 0..4 {
      sketch.add_line(corners[index], corners[(index + 1) % 4]).unwrap();
    }
    let center = sketch.add_point(5.0, 5.0).unwrap();
    sketch.add_circle(center, 2.0).unwrap();
    sketch
  }

  #[test]
  fn curves_points_and_styles_follow_the_state() {
    let mut sketch = square_with_hole();
    let line = sketch
      .entities()
      .find(|(_, e)| matches!(e.kind, EntityKind::Line { .. }))
      .unwrap()
      .0;
    let circle = sketch
      .entities()
      .find(|(_, e)| matches!(e.kind, EntityKind::Circle { .. }))
      .unwrap()
      .0;
    sketch.set_construction(circle, true).unwrap();
    let marks = Marks {
      selected: &[line],
      ..Marks::default()
    };
    let items = sketch_items(&sketch, frame(), true, &marks);
    let strokes: Vec<Stroke> = items
      .iter()
      .filter_map(|item| match item {
        OverlayItem::Curve { stroke, .. } => Some(*stroke),
        _ => None,
      })
      .collect();
    assert_eq!(strokes.len(), 5);
    assert_eq!(strokes[0], Stroke::Selected);
    assert!(strokes[1..4].iter().all(|s| *s == Stroke::Active));
    assert_eq!(strokes[4], Stroke::Construction);
    assert_eq!(
      items.iter().filter(|i| matches!(i, OverlayItem::Point { .. })).count(),
      5
    );
    let passive = sketch_items(&sketch, frame(), false, &Marks::default());
    assert!(passive.iter().all(|i| matches!(
      i,
      OverlayItem::Curve {
        stroke: Stroke::Sketch | Stroke::Construction,
        ..
      }
    )));
  }

  #[test]
  fn a_profile_with_a_hole_is_one_fill_with_two_rings() {
    let sketch = square_with_hole();
    let profiles = sketch.profiles(&ProfileOptions::default()).unwrap();
    let fills = profile_fills(&profiles, frame(), &[], None);
    assert_eq!(fills.len(), 2, "the ring and the disk inside");
    let ring = fills
      .iter()
      .find_map(|f| match f {
        OverlayItem::Fill { rings, .. } if rings.len() == 2 => Some(rings),
        _ => None,
      })
      .expect("the outer region has a hole");
    assert_eq!(ring[0].len(), 4);
    assert!(ring[1].len() > 20);
  }
}
