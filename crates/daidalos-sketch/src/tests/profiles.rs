use std::f64::consts::PI;

use super::support::{circle, line, points};
use crate::{EntityId, Profile, ProfileOptions, ProfileShape, Sketch, SketchError};

fn find(sketch: &Sketch) -> Vec<Profile> {
  sketch.profiles(&ProfileOptions::default()).unwrap()
}

/// A closed polygon of lines sharing their corner points.
pub(super) fn polygon(sketch: &mut Sketch, corners: &[(f64, f64)]) -> Vec<EntityId> {
  let p = points(sketch, corners);
  (0..p.len())
    .map(|i| sketch.add_line(p[i], p[(i + 1) % p.len()]).unwrap())
    .collect()
}

fn rect(sketch: &mut Sketch, x: f64, y: f64, w: f64, h: f64) -> Vec<EntityId> {
  polygon(sketch, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
}

fn close(a: f64, b: f64) -> bool {
  (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}

/// The area of the lens two circles of radius `r` make with their centres `d` apart.
fn lens(r: f64, d: f64) -> f64 {
  2.0 * r * r * (d / (2.0 * r)).acos() - d / 2.0 * (4.0 * r * r - d * d).sqrt()
}

fn assert_closed(profile: &Profile) {
  for profile_loop in std::iter::once(&profile.outer).chain(&profile.holes) {
    let curves = &profile_loop.curves;
    for (i, curve) in curves.iter().enumerate() {
      let next = curves[(i + 1) % curves.len()].shape.start();
      let end = curve.shape.end();
      assert!((end.0 - next.0).hypot(end.1 - next.1) < 1e-6, "{profile:?}");
    }
  }
}

#[test]
fn an_empty_sketch_has_no_profiles() {
  assert!(find(&Sketch::new()).is_empty());
}

#[test]
fn a_rectangle_is_one_counter_clockwise_profile() {
  let mut sketch = Sketch::new();
  let lines = rect(&mut sketch, 1.0, 2.0, 30.0, 20.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 1);
  let profile = &profiles[0];
  assert!(close(profile.area, 600.0) && close(profile.outer.area, 600.0));
  assert!(profile.holes.is_empty());
  assert_eq!(profile.outer.curves.len(), 4);
  assert_closed(profile);
  assert!((profile.centroid.0 - 16.0).abs() < 1e-9 && (profile.centroid.1 - 12.0).abs() < 1e-9);
  let mut used: Vec<_> = profile.outer.curves.iter().map(|c| c.entity).collect();
  used.sort();
  assert_eq!(used, lines);
}

#[test]
fn a_circle_is_a_profile() {
  let mut sketch = Sketch::new();
  circle(&mut sketch, (3.0, 4.0), 5.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 1);
  assert!(close(profiles[0].area, PI * 25.0));
  let ProfileShape::Arc { sweep, radius, .. } = profiles[0].outer.curves[0].shape else {
    panic!("a circle is an arc");
  };
  assert!(close(sweep, 2.0 * PI) && close(radius, 5.0));
}

#[test]
fn a_rectangle_with_a_circular_hole_gives_the_ring_and_the_disc() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 40.0, 30.0);
  let hole = circle(&mut sketch, (20.0, 15.0), 6.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 2);
  let ring = profiles.iter().find(|p| !p.holes.is_empty()).unwrap();
  let disc = profiles
    .iter()
    .find(|p| p.holes.is_empty() && p.outer.curves.len() == 1)
    .unwrap();
  assert!(close(ring.area, 1200.0 - PI * 36.0));
  assert_eq!(ring.holes.len(), 1);
  assert!(close(ring.holes[0].area, -PI * 36.0));
  assert_eq!(ring.holes[0].curves[0].entity, hole);
  assert!(close(disc.area, PI * 36.0));
  assert_ne!(ring.id, disc.id);
}

#[test]
fn two_overlapping_circles_make_three_regions() {
  let mut sketch = Sketch::new();
  circle(&mut sketch, (0.0, 0.0), 5.0);
  circle(&mut sketch, (6.0, 0.0), 5.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 3);
  let middle = lens(5.0, 6.0);
  let mut areas: Vec<f64> = profiles.iter().map(|p| p.area).collect();
  areas.sort_by(f64::total_cmp);
  let lune = PI * 25.0 - middle;
  assert!(close(areas[0], middle.min(lune)) || close(areas[0], lune));
  assert!(areas.iter().any(|&a| close(a, middle)));
  assert_eq!(areas.iter().filter(|&&a| close(a, lune)).count(), 2);
  profiles.iter().for_each(assert_closed);
  let mut ids: Vec<_> = profiles.iter().map(|p| p.id).collect();
  ids.sort();
  ids.dedup();
  assert_eq!(ids.len(), 3, "regions made of the same entities still get distinct ids");
}

#[test]
fn an_l_shape_is_one_profile_with_its_area() {
  let mut sketch = Sketch::new();
  polygon(
    &mut sketch,
    &[
      (0.0, 0.0),
      (30.0, 0.0),
      (30.0, 10.0),
      (10.0, 10.0),
      (10.0, 30.0),
      (0.0, 30.0),
    ],
  );
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 1);
  assert!(close(profiles[0].area, 500.0));
  assert_eq!(profiles[0].outer.curves.len(), 6);
}

#[test]
fn an_open_chain_has_no_profile() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
  for i in 0..3 {
    sketch.add_line(p[i], p[i + 1]).unwrap();
  }
  assert!(find(&sketch).is_empty());
}

#[test]
fn a_dangling_line_is_ignored() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 10.0, 10.0);
  line(&mut sketch, (10.0, 5.0), (20.0, 5.0));
  line(&mut sketch, (5.0, 5.0), (5.0, 8.0));
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 1);
  assert!(close(profiles[0].area, 100.0));
  assert_eq!(profiles[0].outer.curves.len(), 4);
}

#[test]
fn a_line_across_a_rectangle_splits_it_in_two() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 10.0, 10.0);
  let cut = line(&mut sketch, (4.0, -2.0), (4.0, 12.0));
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 2, "split by the intersection, the overhang is ignored");
  let mut areas: Vec<f64> = profiles.iter().map(|p| p.area).collect();
  areas.sort_by(f64::total_cmp);
  assert!(close(areas[0], 40.0) && close(areas[1], 60.0));
  assert!(profiles.iter().all(|p| p.outer.curves.iter().any(|c| c.entity == cut)));
}

#[test]
fn construction_geometry_is_ignored() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 10.0, 10.0);
  let cut = line(&mut sketch, (4.0, -2.0), (4.0, 12.0));
  sketch.set_construction(cut, true).unwrap();
  assert_eq!(find(&sketch).len(), 1);
}

#[test]
fn duplicate_and_overlapping_curves_do_not_change_the_profile() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 10.0, 10.0);
  let before = find(&sketch);
  // The same bottom edge again, and a longer collinear line that overlaps it.
  line(&mut sketch, (0.0, 0.0), (10.0, 0.0));
  line(&mut sketch, (-5.0, 0.0), (4.0, 0.0));
  circle(&mut sketch, (50.0, 50.0), 2.0);
  let after = find(&sketch);
  assert_eq!(after.len(), 2);
  let rectangle = after.iter().find(|p| p.outer.curves.len() == 4).unwrap();
  assert!(close(rectangle.area, 100.0));
  assert_eq!(
    rectangle.id, before[0].id,
    "the duplicates have higher ids and do not matter"
  );
}

#[test]
fn a_circle_duplicate_and_an_arc_on_it_are_merged() {
  let mut sketch = Sketch::new();
  let c = points(&mut sketch, &[(0.0, 0.0), (5.0, 0.0), (0.0, 5.0)]);
  circle(&mut sketch, (0.0, 0.0), 5.0);
  sketch.add_arc(c[0], c[1], c[2]).unwrap();
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 1);
  assert!(close(profiles[0].area, PI * 25.0));
}

#[test]
fn touching_circles_give_two_profiles() {
  let mut sketch = Sketch::new();
  circle(&mut sketch, (0.0, 0.0), 5.0);
  circle(&mut sketch, (10.0, 0.0), 5.0);
  circle(&mut sketch, (0.0, 20.0), 3.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 3);
  assert!(profiles.iter().all(|p| p.holes.is_empty()));
}

#[test]
fn a_circle_inside_a_circle_touching_it_from_inside() {
  let mut sketch = Sketch::new();
  circle(&mut sketch, (0.0, 0.0), 10.0);
  circle(&mut sketch, (5.0, 0.0), 5.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 2);
  let crescent = profiles
    .iter()
    .find(|p| close(p.area, PI * 75.0))
    .expect("big minus small");
  assert!(crescent.holes.is_empty());
}

#[test]
fn a_rectangle_touching_a_rectangle_along_an_edge_shares_it() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 10.0, 10.0);
  rect(&mut sketch, 10.0, 2.0, 10.0, 6.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 2);
  let mut areas: Vec<f64> = profiles.iter().map(|p| p.area).collect();
  areas.sort_by(f64::total_cmp);
  assert!(close(areas[0], 60.0) && close(areas[1], 100.0));
}

#[test]
fn nesting_goes_several_levels_deep() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 100.0, 100.0);
  rect(&mut sketch, 10.0, 10.0, 80.0, 80.0);
  rect(&mut sketch, 20.0, 20.0, 60.0, 60.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 3);
  let mut areas: Vec<f64> = profiles.iter().map(|p| p.area).collect();
  areas.sort_by(f64::total_cmp);
  assert!(close(areas[0], 6400.0 - 3600.0) && close(areas[1], 3600.0) && close(areas[2], 10000.0 - 6400.0));
  assert_eq!(profiles.iter().filter(|p| p.holes.len() == 1).count(), 2);
}

#[test]
fn two_islands_in_one_face_are_two_holes() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 100.0, 50.0);
  circle(&mut sketch, (25.0, 25.0), 10.0);
  rect(&mut sketch, 60.0, 10.0, 20.0, 20.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 3);
  let outer = profiles.iter().find(|p| p.holes.len() == 2).unwrap();
  assert!(close(outer.area, 5000.0 - PI * 100.0 - 400.0));
}

#[test]
fn a_half_circle_closed_by_a_line_is_a_profile() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (-10.0, 0.0)]);
  sketch.add_arc(p[0], p[1], p[2]).unwrap();
  sketch.add_line(p[2], p[1]).unwrap();
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 1);
  assert!(close(profiles[0].area, PI * 50.0));
  assert_closed(&profiles[0]);
}

#[test]
fn a_rectangle_with_a_rounded_corner() {
  let mut sketch = Sketch::new();
  let p = points(
    &mut sketch,
    &[
      (0.0, 0.0),
      (10.0, 0.0),
      (10.0, 8.0),
      (8.0, 10.0),
      (0.0, 10.0),
      (8.0, 8.0),
    ],
  );
  sketch.add_line(p[0], p[1]).unwrap();
  sketch.add_line(p[1], p[2]).unwrap();
  sketch.add_arc(p[5], p[2], p[3]).unwrap();
  sketch.add_line(p[3], p[4]).unwrap();
  sketch.add_line(p[4], p[0]).unwrap();
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 1);
  assert!(close(profiles[0].area, 100.0 - 4.0 + PI));
  assert_closed(&profiles[0]);
}

#[test]
fn ids_are_stable_when_unrelated_geometry_moves_or_appears() {
  let mut sketch = Sketch::new();
  let lines = rect(&mut sketch, 0.0, 0.0, 10.0, 10.0);
  let other = polygon(&mut sketch, &[(50.0, 0.0), (60.0, 0.0), (60.0, 10.0)]);
  let before = find(&sketch);
  assert_eq!(before.len(), 2);
  let ids: Vec<_> = before.iter().map(|p| (p.outer.curves[0].entity, p.id)).collect();
  // Move the triangle, add more unrelated geometry and a dangling line on the rectangle.
  let corner = match sketch.entity(other[0]).unwrap().kind {
    crate::EntityKind::Line { a, .. } => a,
    _ => unreachable!(),
  };
  sketch.set_point(corner, 55.0, -3.0).unwrap();
  circle(&mut sketch, (100.0, 100.0), 4.0);
  line(&mut sketch, (10.0, 5.0), (15.0, 5.0));
  let after = find(&sketch);
  for entity in [lines[0], other[0]] {
    assert_eq!(
      id_of(&after, entity),
      id_of(&before, entity),
      "the id follows the entities of the profile"
    );
  }
  assert_eq!(ids.len(), 2);
}

fn id_of(profiles: &[Profile], entity: EntityId) -> crate::ProfileId {
  profiles
    .iter()
    .find(|p| p.outer.curves.iter().any(|c| c.entity == entity))
    .unwrap()
    .id
}

#[test]
fn ids_change_when_the_entities_change_and_roundtrip_through_values() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 10.0, 10.0);
  let before = find(&sketch)[0].id;
  line(&mut sketch, (4.0, -2.0), (4.0, 12.0));
  let after = find(&sketch);
  assert!(after.iter().all(|p| p.id != before));
  assert_eq!(crate::ProfileId::from_value(before.value()), before);
}

#[test]
fn profiles_are_found_at_a_scale_of_ten_thousand() {
  let mut sketch = Sketch::new();
  rect(&mut sketch, 0.0, 0.0, 30_000.0, 20_000.0);
  circle(&mut sketch, (15_000.0, 10_000.0), 5_000.0);
  let profiles = find(&sketch);
  assert_eq!(profiles.len(), 2);
  let ring = profiles.iter().find(|p| !p.holes.is_empty()).unwrap();
  assert!((ring.area - (6e8 - PI * 25e6)).abs() < 1e-3);
}

#[test]
fn nearly_touching_geometry_within_the_tolerance_is_joined() {
  let mut sketch = Sketch::new();
  let p = points(&mut sketch, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
  let q = points(&mut sketch, &[(10.0 + 1e-8, 0.0), (10.0, 10.0 + 1e-8), (0.0, 1e-8)]);
  sketch.add_line(p[0], p[1]).unwrap();
  sketch.add_line(q[0], p[2]).unwrap();
  sketch.add_line(q[1], p[3]).unwrap();
  sketch.add_line(p[3], q[2]).unwrap();
  assert_eq!(find(&sketch).len(), 1);
}

#[test]
fn invalid_tolerances_and_huge_sketches_are_refused() {
  let sketch = Sketch::new();
  for tolerance in [0.0, -1.0, 2.0, f64::NAN] {
    assert!(sketch.profiles(&ProfileOptions { tolerance }).is_err());
  }
  assert_eq!(
    SketchError::TooManyPieces(5).to_string(),
    "the sketch splits into more than 5 pieces"
  );
}

#[test]
fn many_crossing_lines_are_handled() {
  let mut sketch = Sketch::new();
  for i in 0..30 {
    let offset = f64::from(i) * 10.0;
    line(&mut sketch, (offset, 0.0), (offset, 290.0));
    line(&mut sketch, (0.0, offset), (290.0, offset));
  }
  // A 29 x 29 grid of cells.
  assert_eq!(find(&sketch).len(), 29 * 29);
}

fn ids_of(sketch: &Sketch) -> Vec<(usize, u64)> {
  let mut ids: Vec<(usize, u64)> = find(sketch)
    .iter()
    .map(|p| {
      (
        p.outer.curves.iter().map(|c| c.entity.index()).min().unwrap(),
        p.id.value(),
      )
    })
    .collect();
  ids.sort();
  ids
}

#[test]
fn ids_of_regions_with_the_same_entities_do_not_swap_under_float_noise() {
  // A circle cut by a diameter: two half discs with a centroid x that differs only by noise.
  let mut half_discs = Sketch::new();
  let p = points(&mut half_discs, &[(0.0, 0.0), (5.0, 0.0), (-5.0, 0.0)]);
  circle(&mut half_discs, (0.0, 0.0), 5.0);
  half_discs.add_line(p[2], p[1]).unwrap();
  let mut lens = Sketch::new();
  circle(&mut lens, (0.0, 0.0), 5.0);
  circle(&mut lens, (6.0, 0.0), 5.0);
  for sketch in [&mut half_discs, &mut lens] {
    let reference = ids_of(sketch);
    assert!(reference.len() >= 2);
    for seed in 1..40 {
      let mut noisy = sketch.clone();
      super::support::jitter(&mut noisy, seed, 1e-12);
      assert_eq!(ids_of(&noisy), reference, "seed {seed}");
    }
  }
}
