//! Stable profile ids and centroids.

use std::cmp::Ordering;
use std::f64::consts::PI;

use super::{Profile, ProfileId, ProfileLoop, ProfileShape};
use crate::geometry::Pt;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv(hash: u64, bytes: &[u8]) -> u64 {
  bytes
    .iter()
    .fold(hash, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME))
}

/// The sorted, unique entity indices of a loop.
fn entity_set(profile_loop: &ProfileLoop) -> Vec<u64> {
  let mut set: Vec<u64> = profile_loop
    .curves
    .iter()
    .map(|curve| curve.entity.index() as u64)
    .collect();
  set.sort_unstable();
  set.dedup();
  set
}

/// The hash of the entities of a profile: its outer loop, then its holes (sorted), each as a sorted list of entity
/// indices. Geometry does not take part, so moving or resizing entities keeps the hash.
pub(super) fn entity_hash(profile: &Profile) -> u64 {
  let mut holes: Vec<Vec<u64>> = profile.holes.iter().map(entity_set).collect();
  holes.sort();
  let mut hash = FNV_OFFSET;
  for index in entity_set(&profile.outer) {
    hash = fnv(hash, &index.to_le_bytes());
  }
  for hole in holes {
    hash = fnv(hash, &[0xFE]);
    for index in hole {
      hash = fnv(hash, &index.to_le_bytes());
    }
  }
  hash
}

/// Gives every profile its id: the entity hash, and for profiles that share a hash (the regions that two overlapping
/// circles make) the hash combined with the rank of the profile among them by centroid (x, then y).
pub(super) fn assign_ids(profiles: &mut [Profile]) {
  let hashes: Vec<u64> = profiles.iter().map(entity_hash).collect();
  for (index, hash) in hashes.iter().enumerate() {
    let rank = (0..profiles.len())
      .filter(|&other| hashes[other] == *hash && precedes(&profiles[other], &profiles[index]))
      .count();
    let id = if rank == 0 {
      *hash
    } else {
      fnv(*hash, &(rank as u64).to_le_bytes())
    };
    profiles[index].id = ProfileId(id);
  }
}

/// Centroids closer than this (millimetres) in one coordinate count as equal there, so float noise cannot swap ids.
const CENTROID_TOLERANCE: f64 = 1e-5;

fn compare_coordinate(a: f64, b: f64) -> Ordering {
  if (a - b).abs() <= CENTROID_TOLERANCE {
    Ordering::Equal
  } else {
    a.total_cmp(&b)
  }
}

/// The order of profiles with the same entity hash: centroid x, then y (each with a tolerance), then the entities of
/// the outer loop. Profiles that tie on everything share an id.
fn rank_order(a: &Profile, b: &Profile) -> Ordering {
  compare_coordinate(a.centroid.0, b.centroid.0)
    .then_with(|| compare_coordinate(a.centroid.1, b.centroid.1))
    .then_with(|| entity_set(&a.outer).cmp(&entity_set(&b.outer)))
}

fn precedes(a: &Profile, b: &Profile) -> bool {
  rank_order(a, b).is_lt()
}

/// The corner points of a loop with arcs approximated by a point every 10 degrees at most.
fn polygon(profile_loop: &ProfileLoop) -> Vec<Pt> {
  let mut points = Vec::new();
  for curve in &profile_loop.curves {
    match curve.shape {
      ProfileShape::Line { start, .. } => points.push(start),
      ProfileShape::Arc {
        center,
        radius,
        start_angle,
        sweep,
      } => {
        let steps = (sweep.abs() / (PI / 18.0)).ceil().max(1.0) as usize;
        for step in 0..steps {
          let angle = start_angle + sweep * step as f64 / steps as f64;
          points.push((center.0 + radius * angle.cos(), center.1 + radius * angle.sin()));
        }
      }
    }
  }
  points
}

/// Signed area and area-weighted centroid sum (`area * centroid`) of a polygon.
fn moments(points: &[Pt]) -> (f64, Pt) {
  let (mut area, mut cx, mut cy) = (0.0, 0.0, 0.0);
  for (index, &p) in points.iter().enumerate() {
    let q = points[(index + 1) % points.len()];
    let cross = p.0 * q.1 - q.0 * p.1;
    area += cross / 2.0;
    cx += (p.0 + q.0) * cross / 6.0;
    cy += (p.1 + q.1) * cross / 6.0;
  }
  (area, (cx, cy))
}

/// The centroid of the region (outer loop minus holes), approximated with arcs as polylines.
pub(super) fn centroid(outer: &ProfileLoop, holes: &[ProfileLoop]) -> Pt {
  let (mut area, mut sum) = (0.0, (0.0, 0.0));
  for profile_loop in std::iter::once(outer).chain(holes) {
    let (a, weighted) = moments(&polygon(profile_loop));
    area += a;
    sum = (sum.0 + weighted.0, sum.1 + weighted.1);
  }
  if area.abs() < 1e-300 {
    (0.0, 0.0)
  } else {
    (sum.0 / area, sum.1 / area)
  }
}
