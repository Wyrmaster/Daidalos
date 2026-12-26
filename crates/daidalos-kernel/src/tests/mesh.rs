//! Tessellation and distance queries.

use std::f64::consts::PI;

use super::support::{cuboid, face_near, sphere};
use super::{assert_close, assert_near, failure};
use crate::{Kernel, Mesh, MeshQuality};

fn triangle_vertices(mesh: &Mesh, triangle: usize) -> [[f64; 3]; 3] {
  let corner = |slot: usize| mesh.positions[mesh.indices[triangle * 3 + slot] as usize].map(f64::from);
  [corner(0), corner(1), corner(2)]
}

fn cross_of_triangle(vertices: [[f64; 3]; 3]) -> [f64; 3] {
  let u: Vec<f64> = (0..3).map(|i| vertices[1][i] - vertices[0][i]).collect();
  let v: Vec<f64> = (0..3).map(|i| vertices[2][i] - vertices[0][i]).collect();
  [
    u[1] * v[2] - u[2] * v[1],
    u[2] * v[0] - u[0] * v[2],
    u[0] * v[1] - u[1] * v[0],
  ]
}

fn mesh_area(mesh: &Mesh) -> f64 {
  (0..mesh.triangle_count())
    .map(|triangle| {
      let cross = cross_of_triangle(triangle_vertices(mesh, triangle));
      0.5 * cross.iter().map(|value| value * value).sum::<f64>().sqrt()
    })
    .sum()
}

#[test]
fn box_mesh_has_twelve_triangles() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let mesh = kernel.mesh(&shape, MeshQuality::Normal).unwrap();
  assert_eq!(mesh.triangle_count(), 12);
  assert_eq!(mesh.positions.len(), 24);
  assert_eq!(mesh.normals.len(), mesh.positions.len());
  assert_eq!(mesh.face_ranges.len(), 6);
  assert!(mesh.face_ranges.iter().all(|range| range.end - range.start == 6));
  assert_eq!(mesh.edge_polylines.len(), 12);
  assert!(mesh.edge_polylines.iter().all(|polyline| polyline.len() == 2));
  assert_near(mesh_area(&mesh), 2.0 * (6.0 + 8.0 + 12.0));
}

#[test]
fn box_triangles_face_outwards_and_belong_to_their_face() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let mesh = kernel.mesh(&shape, MeshQuality::Coarse).unwrap();
  for (face, range) in mesh.face_ranges.iter().enumerate() {
    let info = kernel.face_info(&shape, face).unwrap();
    for triangle in (range.start as usize / 3)..(range.end as usize / 3) {
      let vertices = triangle_vertices(&mesh, triangle);
      let cross = cross_of_triangle(vertices);
      let dot: f64 = cross.iter().zip(info.normal).map(|(a, b)| a * b).sum();
      assert!(dot > 0.0, "triangle {triangle} of face {face} points inwards");
      let offset: f64 = (0..3)
        .map(|i| (vertices[0][i] - info.centroid[i]) * info.normal[i])
        .sum();
      assert!(offset.abs() < 1e-5);
    }
  }
  for (normal, position) in mesh.normals.iter().zip(&mesh.positions) {
    let length = normal.iter().map(|value| f64::from(*value).powi(2)).sum::<f64>().sqrt();
    assert!((length - 1.0).abs() < 1e-5);
    assert!(position.iter().all(|value| (-1e-5..=4.00001).contains(value)));
  }
}

#[test]
fn edge_polylines_follow_the_edges() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 2.0, 3.0, 4.0);
  let mesh = kernel.mesh(&shape, MeshQuality::Normal).unwrap();
  for (edge, polyline) in mesh.edge_polylines.iter().enumerate() {
    let info = kernel.edge_info(&shape, edge).unwrap();
    let first = polyline[0].map(f64::from);
    let last = polyline[polyline.len() - 1].map(f64::from);
    let (start, end) = if first == info.start.map(|v| v as f32).map(f64::from) {
      (first, last)
    } else {
      (last, first)
    };
    assert_close(start, info.start);
    assert_close(end, info.end);
  }
}

#[test]
fn cylinder_mesh_area_is_close_to_the_analytic_area() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(5.0, 10.0).unwrap();
  let mesh = kernel.mesh(&shape, MeshQuality::Normal).unwrap();
  let analytic = 2.0 * PI * 5.0 * 10.0 + 2.0 * PI * 25.0;
  assert!(
    (mesh_area(&mesh) - analytic).abs() < 0.01 * analytic,
    "{} vs {analytic}",
    mesh_area(&mesh)
  );
  assert!(mesh.edge_polylines.iter().any(|polyline| polyline.len() > 8));
}

#[test]
fn sphere_mesh_area_is_close_to_the_analytic_area_and_normals_point_outwards() {
  let kernel = Kernel::lock();
  let shape = sphere(&kernel, 10.0);
  let mesh = kernel.mesh(&shape, MeshQuality::Fine).unwrap();
  let analytic = 4.0 * PI * 100.0;
  assert!(
    (mesh_area(&mesh) - analytic).abs() < 0.005 * analytic,
    "{}",
    mesh_area(&mesh)
  );
  for (normal, position) in mesh.normals.iter().zip(&mesh.positions) {
    let dot: f32 = normal.iter().zip(position).map(|(n, p)| n * p / 10.0).sum();
    assert!(dot > 0.99, "normal {normal:?} at {position:?}");
  }
}

#[test]
fn finer_presets_make_more_triangles() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(5.0, 10.0).unwrap();
  let count = |quality| kernel.mesh(&shape, quality).unwrap().triangle_count();
  let (coarse, normal, fine) = (
    count(MeshQuality::Coarse),
    count(MeshQuality::Normal),
    count(MeshQuality::Fine),
  );
  assert!(coarse < normal && normal < fine, "{coarse} {normal} {fine}");
}

#[test]
fn meshing_leaves_the_shape_unchanged() {
  let kernel = Kernel::lock();
  let shape = kernel.make_cylinder(5.0, 10.0).unwrap();
  let first = kernel.mesh(&shape, MeshQuality::Coarse).unwrap();
  let fine = kernel.mesh(&shape, MeshQuality::Fine).unwrap();
  let again = kernel.mesh(&shape, MeshQuality::Coarse).unwrap();
  assert_eq!(first, again);
  assert!(fine.triangle_count() > first.triangle_count());
}

#[test]
fn mesh_parameters_are_validated() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 1.0, 1.0, 1.0);
  assert!(failure(kernel.mesh_with(&shape, 0.0, 0.3)).contains("deviation"));
  assert!(failure(kernel.mesh_with(&shape, f64::NAN, 0.3)).contains("deviation"));
  assert!(failure(kernel.mesh_with(&shape, 0.1, 0.0)).contains("angle"));
  assert!(failure(kernel.mesh_with(&shape, 0.1, 4.0)).contains("angle"));
}

#[test]
fn absurdly_fine_meshes_are_refused() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 100.0, 100.0, 100.0);
  assert!(failure(kernel.mesh_with(&shape, 1e-6, 0.01)).contains("too many triangles"));
}

#[test]
fn distance_between_two_boxes() {
  let kernel = Kernel::lock();
  let first = cuboid(&kernel, 10.0, 10.0, 10.0);
  let second = kernel.move_shape(&first, [25.0, 3.0, 0.0], None).unwrap();
  let result = kernel.distance(&first, &second).unwrap();
  assert_near(result.distance, 15.0);
  assert_near(result.point_a[0], 10.0);
  assert_near(result.point_b[0], 25.0);
  assert_near(kernel.distance(&second, &first).unwrap().distance, 15.0);
}

#[test]
fn diagonal_distance_between_two_boxes() {
  let kernel = Kernel::lock();
  let first = cuboid(&kernel, 10.0, 10.0, 10.0);
  let second = kernel.move_shape(&first, [13.0, 14.0, 0.0], None).unwrap();
  assert_near(kernel.distance(&first, &second).unwrap().distance, 5.0);
}

#[test]
fn touching_and_overlapping_boxes_have_distance_zero() {
  let kernel = Kernel::lock();
  let first = cuboid(&kernel, 10.0, 10.0, 10.0);
  let touching = kernel.move_shape(&first, [10.0, 0.0, 0.0], None).unwrap();
  let overlapping = kernel.move_shape(&first, [5.0, 5.0, 5.0], None).unwrap();
  assert!(kernel.distance(&first, &touching).unwrap().distance < 1e-9);
  assert!(kernel.distance(&first, &overlapping).unwrap().distance < 1e-9);
}

#[test]
fn distance_from_a_point_to_a_shape() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let result = kernel.point_distance(&shape, [3.0, 4.0, 30.0]).unwrap();
  assert_near(result.distance, 20.0);
  assert_close(result.point_a, [3.0, 4.0, 10.0]);
  assert_close(result.point_b, [3.0, 4.0, 30.0]);
  let top = face_near(&kernel, &shape, [5.0, 5.0, 10.0]);
  let plane = kernel.face_plane(&shape, top).unwrap();
  assert_near(kernel.point_distance(&shape, plane.origin).unwrap().distance, 0.0);
  assert!(failure(kernel.point_distance(&shape, [f64::NAN, 0.0, 0.0])).contains("point"));
}
