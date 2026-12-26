//! Which face a loop of another component lies in: bounded faces with the loops that are holes in them.

use std::collections::HashMap;

use super::geo::Seg;
use super::graph::{Face, segment};
use super::pieces::Edge;

/// A bounded face and the outer boundaries of the components that lie directly inside it.
#[derive(Debug)]
pub(super) struct Region {
  /// Index of the bounded face.
  pub outer: usize,
  /// Indices of the faces that are the outside of a component inside the region.
  pub holes: Vec<usize>,
}

fn segments(edges: &[Edge], face: &Face) -> Vec<Seg> {
  face.halves.iter().map(|&half| segment(edges, half)).collect()
}

/// For every component the face that is its outside (the walk with the most negative area).
fn outsides(faces: &[Face], min_area: f64) -> HashMap<usize, usize> {
  let mut outside: HashMap<usize, usize> = HashMap::new();
  for (index, face) in faces.iter().enumerate().filter(|(_, face)| face.area < -min_area) {
    let better = outside
      .get(&face.component)
      .is_none_or(|&known| face.area < faces[known].area);
    if better {
      outside.insert(face.component, index);
    }
  }
  outside
}

/// The smallest bounded face of another component that encloses the outside walk `hole`.
fn parent_of(edges: &[Edge], faces: &[Face], bounded: &[usize], hole: usize) -> Option<usize> {
  let p = segment(edges, faces[hole].halves[0]).start();
  bounded
    .iter()
    .copied()
    .filter(|&index| faces[index].component != faces[hole].component)
    .filter(|&index| faces[index].area > -faces[hole].area)
    .filter(|&index| {
      segments(edges, &faces[index])
        .iter()
        .map(|seg| seg.crossings(p))
        .sum::<i32>()
        != 0
    })
    .min_by(|&a, &b| faces[a].area.total_cmp(&faces[b].area))
}

/// Finds the bounded faces and puts the outside of every component into the smallest face that encloses it.
pub(super) fn regions(edges: &[Edge], faces: &[Face], min_area: f64) -> Vec<Region> {
  let bounded: Vec<usize> = (0..faces.len()).filter(|&index| faces[index].area > min_area).collect();
  let mut regions: Vec<Region> = bounded
    .iter()
    .map(|&outer| Region {
      outer,
      holes: Vec::new(),
    })
    .collect();
  let mut outsides: Vec<usize> = outsides(faces, min_area).into_values().collect();
  outsides.sort_unstable();
  for hole in outsides {
    if let Some(parent) = parent_of(edges, faces, &bounded, hole)
      && let Some(region) = regions.iter_mut().find(|region| region.outer == parent)
    {
      region.holes.push(hole);
    }
  }
  regions
}
