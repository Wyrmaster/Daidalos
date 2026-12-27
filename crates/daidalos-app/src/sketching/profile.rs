//! Which profile a point of the sketch plane is in (T-37, AC-3.9; pure). A profile is one region: its outer loop without
//! its holes (a ring is one profile), and what lies inside a hole is a profile of its own, so the smallest profile that
//! contains the point is the one meant.

use daidalos_sketch::Profile;

use super::geom::Pt;
use super::render::loop_points;

/// Whether `p` is inside the polygon (even-odd rule; the points on the boundary count either way).
fn inside(ring: &[Pt], p: Pt) -> bool {
  let mut crossings = false;
  let mut previous = ring.last().copied();
  for &current in ring {
    if let Some(before) = previous
      && (current.1 > p.1) != (before.1 > p.1)
      && p.0 < (before.0 - current.0) * (p.1 - current.1) / (before.1 - current.1) + current.0
    {
      crossings = !crossings;
    }
    previous = Some(current);
  }
  crossings
}

/// Whether the point is in the region of the profile: inside the outer loop and outside every hole.
pub fn contains(profile: &Profile, p: Pt) -> bool {
  inside(&loop_points(&profile.outer), p) && !profile.holes.iter().any(|hole| inside(&loop_points(hole), p))
}

/// The smallest profile that contains the point.
pub fn profile_at(profiles: &[Profile], p: Pt) -> Option<&Profile> {
  profiles
    .iter()
    .filter(|profile| contains(profile, p))
    .min_by(|a, b| a.area.total_cmp(&b.area))
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_sketch::{EntityId, ProfileOptions, Sketch};

  fn square(sketch: &mut Sketch, from: f64, to: f64) -> Vec<EntityId> {
    let corners = [(from, from), (to, from), (to, to), (from, to)].map(|p| sketch.add_point(p.0, p.1).unwrap());
    (0..4)
      .map(|i| sketch.add_line(corners[i], corners[(i + 1) % 4]).unwrap())
      .collect()
  }

  /// A 30 square with a 10 square hole in the middle (10..20) and a 4 square island inside the hole.
  fn ring_with_island() -> Vec<Profile> {
    let mut sketch = Sketch::new();
    square(&mut sketch, 0.0, 30.0);
    square(&mut sketch, 10.0, 20.0);
    square(&mut sketch, 13.0, 17.0);
    sketch.profiles(&ProfileOptions::default()).unwrap()
  }

  #[test]
  fn a_ring_is_one_profile_and_the_island_in_its_hole_is_another() {
    let profiles = ring_with_island();
    assert_eq!(profiles.len(), 3, "the ring, the band around the island and the island");
    let ring = profile_at(&profiles, (5.0, 5.0)).unwrap();
    assert!((ring.area - (900.0 - 100.0)).abs() < 1e-9);
    assert_eq!(ring.holes.len(), 1);
    let island = profile_at(&profiles, (15.0, 15.0)).unwrap();
    assert!((island.area - 16.0).abs() < 1e-9);
    let band = profile_at(&profiles, (11.0, 15.0)).unwrap();
    assert!((band.area - (100.0 - 16.0)).abs() < 1e-9);
  }

  #[test]
  fn a_point_outside_every_profile_hits_none() {
    let profiles = ring_with_island();
    assert!(profile_at(&profiles, (40.0, 5.0)).is_none());
    assert!(profile_at(&[], (0.0, 0.0)).is_none());
  }
}
