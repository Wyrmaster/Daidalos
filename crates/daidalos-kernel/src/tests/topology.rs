//! Edge and face queries.

use std::f64::consts::PI;

use super::support::{cuboid, edge_near, face_near};
use super::{assert_close, assert_near, failure};
use crate::{Kernel, SurfaceKind};

#[test]
fn a_box_has_six_faces_and_twelve_edges() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  assert_eq!(kernel.face_count(&shape).unwrap(), 6);
  assert_eq!(kernel.edge_count(&shape).unwrap(), 12);
}

#[test]
fn face_signature_of_the_top_face() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let top = face_near(&kernel, &shape, [1.0, 1.5, 4.0]);
  let info = kernel.face_info(&shape, top).unwrap();
  assert_eq!(info.surface, SurfaceKind::Plane);
  assert_near(info.area, 6.0);
  assert_close(info.centroid, [1.0, 1.5, 4.0]);
  assert_close(info.normal, [0.0, 0.0, 1.0]);
  let bottom = face_near(&kernel, &shape, [1.0, 1.5, 0.0]);
  assert_close(kernel.face_info(&shape, bottom).unwrap().normal, [0.0, 0.0, -1.0]);
}

#[test]
fn face_plane_is_oriented_outwards() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let side = face_near(&kernel, &shape, [2.0, 1.5, 2.0]);
  let plane = kernel.face_plane(&shape, side).unwrap();
  assert_close(plane.origin, [2.0, 1.5, 2.0]);
  assert_close(plane.normal, [1.0, 0.0, 0.0]);
  let dot: f64 = plane.x_dir.iter().zip(plane.normal).map(|(a, b)| a * b).sum();
  assert!(dot.abs() < 1e-9);
}

#[test]
fn cylinder_faces_have_their_surface_kinds() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(2.0, 5.0).unwrap();
  assert_eq!(kernel.face_count(&shape).unwrap(), 3);
  let kinds: Vec<_> = (0..3).map(|i| kernel.face_info(&shape, i).unwrap().surface).collect();
  assert_eq!(kinds.iter().filter(|kind| **kind == SurfaceKind::Cylinder).count(), 1);
  assert_eq!(kinds.iter().filter(|kind| **kind == SurfaceKind::Plane).count(), 2);
  let cylinder = (0..3).find(|&i| kinds[i] == SurfaceKind::Cylinder).unwrap();
  assert_near(kernel.face_info(&shape, cylinder).unwrap().area, 2.0 * PI * 2.0 * 5.0);
  assert!(failure(kernel.face_plane(&shape, cylinder)).contains("not planar"));
}

#[test]
fn edge_signature_and_adjacent_faces() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let index = edge_near(&kernel, &shape, [2.0, 0.0, 2.0]);
  let info = kernel.edge_info(&shape, index).unwrap();
  assert_near(info.length, 4.0);
  assert_close(info.centroid, [2.0, 0.0, 2.0]);
  assert_close(info.midpoint, [2.0, 0.0, 2.0]);
  assert_near((info.end[2] - info.start[2]).abs(), 4.0);
  let faces = kernel.edge_faces(&shape, index).unwrap();
  assert_eq!(faces.len(), 2);
  let mut centroids: Vec<_> = faces
    .iter()
    .map(|&face| kernel.face_info(&shape, face).unwrap().centroid)
    .collect();
  centroids.sort_by(|a, b| a[0].total_cmp(&b[0]));
  assert_close(centroids[0], [1.0, 0.0, 2.0]);
  assert_close(centroids[1], [2.0, 1.5, 2.0]);
}

#[test]
fn indices_out_of_range_are_errors() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 1.0, 1.0, 1.0);
  assert!(failure(kernel.face_info(&shape, 6)).contains("does not exist"));
  assert!(failure(kernel.edge_info(&shape, 12)).contains("does not exist"));
  assert!(failure(kernel.edge_faces(&shape, 99)).contains("does not exist"));
  assert!(failure(kernel.face_plane(&shape, usize::MAX)).contains("out of range"));
}

#[test]
fn enumeration_is_stable_for_a_moved_copy() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let moved = kernel.move_shape(&shape, [10.0, 0.0, 0.0], None).unwrap();
  for index in 0..6 {
    let before = kernel.face_info(&shape, index).unwrap();
    let after = kernel.face_info(&moved, index).unwrap();
    assert_close(
      after.centroid,
      [before.centroid[0] + 10.0, before.centroid[1], before.centroid[2]],
    );
    assert_close(after.normal, before.normal);
  }
}

#[test]
fn bulk_queries_match_the_single_queries() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(5.0, 10.0).unwrap();
  let faces = kernel.face_infos(&shape).unwrap();
  assert_eq!(faces.len(), kernel.face_count(&shape).unwrap());
  for (index, info) in faces.iter().enumerate() {
    assert_eq!(*info, kernel.face_info(&shape, index).unwrap());
  }
  let edges = kernel.edge_infos(&shape).unwrap();
  let adjacent = kernel.edge_face_map(&shape).unwrap();
  assert_eq!(edges.len(), kernel.edge_count(&shape).unwrap());
  assert_eq!(adjacent.len(), edges.len());
  for (index, info) in edges.iter().enumerate() {
    assert_eq!(*info, kernel.edge_info(&shape, index).unwrap());
    assert_eq!(adjacent[index], kernel.edge_faces(&shape, index).unwrap());
  }
}

#[test]
fn seam_edges_report_one_face_and_are_not_degenerate() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(5.0, 10.0).unwrap();
  let map = kernel.edge_face_map(&shape).unwrap();
  assert!(map.iter().any(|faces| faces.len() == 1));
  assert!(map.iter().all(|faces| !faces.is_empty() && faces.len() <= 2));
  assert!(kernel.edge_infos(&shape).unwrap().iter().all(|edge| !edge.degenerate));
}

#[test]
fn the_poles_of_a_sphere_are_degenerate_edges() {
  let kernel = Kernel::lock();
  let shape = super::support::sphere(&kernel, 3.0);
  let edges = kernel.edge_infos(&shape).unwrap();
  assert!(edges.iter().any(|edge| edge.degenerate));
  assert!(
    edges
      .iter()
      .filter(|edge| !edge.degenerate)
      .all(|edge| edge.length > 1.0)
  );
}
