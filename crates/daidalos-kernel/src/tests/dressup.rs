//! Fillet, chamfer, shell, draft and hole, with analytic volumes.

use std::f64::consts::PI;

use super::support::{cuboid, edge_near, face_near};
use super::{assert_close, assert_near, failure};
use crate::{DraftParams, HoleDepth, HoleKind, HoleParams, Kernel, Plane, Shape};

fn volume(kernel: &Kernel, shape: &Shape) -> f64 {
  kernel.volume(shape).unwrap()
}

#[test]
fn fillet_of_a_box_edge_removes_the_corner_wedge() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let edge = edge_near(&kernel, &shape, [10.0, 10.0, 5.0]);
  let result = kernel.fillet(&shape, &[edge], 2.0).unwrap();
  assert_near(volume(&kernel, &result), 1000.0 - (1.0 - PI / 4.0) * 4.0 * 10.0);
  assert_eq!(kernel.face_count(&result).unwrap(), 7);
}

#[test]
fn fillet_of_all_top_edges() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 20.0, 20.0, 10.0);
  let top = face_near(&kernel, &shape, [10.0, 10.0, 10.0]);
  let edges: Vec<_> = (0..kernel.edge_count(&shape).unwrap())
    .filter(|&edge| kernel.edge_faces(&shape, edge).unwrap().contains(&top))
    .collect();
  assert_eq!(edges.len(), 4);
  let result = kernel.fillet(&shape, &edges, 1.0).unwrap();
  // The fillets meet in mitres at the corners (the vertical edges stay sharp). With a(t) = 1 - sqrt(1 - t^2) the
  // removed height at distance 1 - t from a side, the four sides of length 18 remove 18 * (1 - pi/4) each and every
  // corner removes the integral of max(a(x), a(y)) over the unit square, which is 1/3.
  let removed = 72.0 * (1.0 - PI / 4.0) + 4.0 / 3.0;
  assert_near(volume(&kernel, &result), 4000.0 - removed);
}

#[test]
fn chamfer_of_a_box_edge_removes_half_a_square() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let edge = edge_near(&kernel, &shape, [0.0, 0.0, 5.0]);
  let result = kernel.chamfer(&shape, &[edge], 3.0).unwrap();
  assert_near(volume(&kernel, &result), 1000.0 - 4.5 * 10.0);
}

#[test]
fn fillet_and_chamfer_reject_bad_input() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let edge = edge_near(&kernel, &shape, [0.0, 0.0, 5.0]);
  assert!(failure(kernel.fillet(&shape, &[edge], 100.0)).contains("fillet"));
  assert!(failure(kernel.chamfer(&shape, &[edge], 100.0)).contains("chamfer"));
  assert!(failure(kernel.fillet(&shape, &[edge], 0.0)).contains("fillet radius"));
  assert!(failure(kernel.fillet(&shape, &[edge], f64::NAN)).contains("fillet radius"));
  assert!(failure(kernel.chamfer(&shape, &[edge], -1.0)).contains("chamfer distance"));
  assert!(failure(kernel.fillet(&shape, &[], 1.0)).contains("at least one edge"));
  assert!(failure(kernel.fillet(&shape, &[40], 1.0)).contains("edge 40 does not exist"));
  let face = kernel
    .build_profile(&Plane::XY, &super::profile::rectangle(0.0, 0.0, 1.0, 1.0), &[])
    .unwrap();
  assert!(failure(kernel.fillet(&face, &[0], 0.1)).contains("solid"));
}

#[test]
fn duplicate_edge_indices_count_once() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let edge = edge_near(&kernel, &shape, [0.0, 0.0, 5.0]);
  let result = kernel.chamfer(&shape, &[edge, edge], 3.0).unwrap();
  assert_near(volume(&kernel, &result), 1000.0 - 4.5 * 10.0);
}

#[test]
fn shell_of_a_box_with_an_open_top() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 20.0, 30.0);
  let top = face_near(&kernel, &shape, [5.0, 10.0, 30.0]);
  let result = kernel.shell(&shape, &[top], 2.0).unwrap();
  assert_near(volume(&kernel, &result), 6000.0 - 6.0 * 16.0 * 28.0);
  assert_eq!(kernel.face_count(&result).unwrap(), 11);
}

#[test]
fn shell_without_open_faces_has_a_closed_cavity() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 20.0, 30.0);
  let result = kernel.shell(&shape, &[], 2.0).unwrap();
  assert_near(volume(&kernel, &result), 6000.0 - 6.0 * 16.0 * 26.0);
  // Outer skin plus the inner skin of the closed void: twelve faces and both surface areas.
  assert_eq!(kernel.face_count(&result).unwrap(), 12);
  assert_near(
    kernel.area(&result).unwrap(),
    2.0 * (200.0 + 300.0 + 600.0) + 2.0 * (96.0 + 156.0 + 416.0),
  );
}

#[test]
fn shell_rejects_bad_thickness_and_faces() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 20.0, 30.0);
  let top = face_near(&kernel, &shape, [5.0, 10.0, 30.0]);
  assert!(failure(kernel.shell(&shape, &[top], 8.0)).contains("shell"));
  assert!(failure(kernel.shell(&shape, &[top], 0.0)).contains("wall thickness"));
  assert!(failure(kernel.shell(&shape, &[9], 1.0)).contains("face 9 does not exist"));
}

fn side_faces(kernel: &Kernel, shape: &Shape) -> Vec<usize> {
  (0..kernel.face_count(shape).unwrap())
    .filter(|&face| kernel.face_info(shape, face).unwrap().normal[2].abs() < 0.5)
    .collect()
}

fn draft_params(faces: Vec<usize>, angle: f64) -> DraftParams {
  DraftParams {
    faces,
    pull_direction: [0.0, 0.0, 1.0],
    angle,
    neutral_plane: Plane::XY,
  }
}

#[test]
fn draft_narrows_a_box_into_a_frustum() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let angle = 5.0_f64.to_radians();
  let result = kernel
    .draft(&shape, &draft_params(side_faces(&kernel, &shape), angle))
    .unwrap();
  let top = 10.0 - 2.0 * 10.0 * angle.tan();
  assert_near(volume(&kernel, &result), 10.0 / 3.0 * (100.0 + 10.0 * top + top * top));
  let bounds = kernel.bounding_box(&result).unwrap();
  assert_close(bounds.min, [0.0, 0.0, 0.0]);
  assert_close(bounds.max, [10.0, 10.0, 10.0]);
}

#[test]
fn negative_draft_widens_the_box() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let angle = 5.0_f64.to_radians();
  let result = kernel
    .draft(&shape, &draft_params(side_faces(&kernel, &shape), -angle))
    .unwrap();
  assert!(volume(&kernel, &result) > 1000.0);
}

#[test]
fn draft_rejects_bad_input() {
  let kernel = Kernel::lock();
  let shape = cuboid(&kernel, 10.0, 10.0, 10.0);
  let faces = side_faces(&kernel, &shape);
  assert!(failure(kernel.draft(&shape, &draft_params(faces.clone(), 0.0))).contains("draft angle"));
  assert!(failure(kernel.draft(&shape, &draft_params(faces.clone(), 3.0))).contains("draft angle"));
  assert!(failure(kernel.draft(&shape, &draft_params(vec![], 0.1))).contains("at least one face"));
  assert!(failure(kernel.draft(&shape, &draft_params(vec![77], 0.1))).contains("face 77"));
  let mut zero_pull = draft_params(faces.clone(), 0.1);
  zero_pull.pull_direction = [0.0; 3];
  assert!(failure(kernel.draft(&shape, &zero_pull)).contains("pull direction"));
  let mut parallel = draft_params(faces, 0.1);
  parallel.neutral_plane = Plane::XY;
  parallel.pull_direction = [1.0, 0.0, 0.0];
  assert!(kernel.draft(&shape, &parallel).is_err());
}

fn plate(kernel: &Kernel) -> Shape {
  cuboid(kernel, 20.0, 20.0, 10.0)
}

fn hole(kind: HoleKind, depth: HoleDepth) -> HoleParams {
  HoleParams {
    position: [10.0, 10.0, 10.0],
    direction: [0.0, 0.0, -1.0],
    diameter: 4.0,
    kind,
    depth,
  }
}

#[test]
fn simple_blind_hole() {
  let kernel = Kernel::lock();
  let result = kernel
    .hole(&plate(&kernel), &hole(HoleKind::Simple, HoleDepth::Distance(6.0)))
    .unwrap();
  assert_near(volume(&kernel, &result), 4000.0 - PI * 4.0 * 6.0);
}

#[test]
fn simple_through_hole() {
  let kernel = Kernel::lock();
  let result = kernel
    .hole(&plate(&kernel), &hole(HoleKind::Simple, HoleDepth::Through))
    .unwrap();
  assert_near(volume(&kernel, &result), 4000.0 - PI * 4.0 * 10.0);
  assert_eq!(kernel.face_count(&result).unwrap(), 7);
}

#[test]
fn counterbore_hole() {
  let kernel = Kernel::lock();
  let kind = HoleKind::Counterbore {
    head_diameter: 8.0,
    head_depth: 2.0,
  };
  let result = kernel
    .hole(&plate(&kernel), &hole(kind, HoleDepth::Distance(6.0)))
    .unwrap();
  assert_near(volume(&kernel, &result), 4000.0 - PI * 16.0 * 2.0 - PI * 4.0 * 4.0);
  let through = kernel.hole(&plate(&kernel), &hole(kind, HoleDepth::Through)).unwrap();
  assert_near(volume(&kernel, &through), 4000.0 - PI * 16.0 * 2.0 - PI * 4.0 * 8.0);
}

#[test]
fn countersink_hole() {
  let kernel = Kernel::lock();
  let kind = HoleKind::Countersink {
    head_diameter: 8.0,
    angle: PI / 2.0,
  };
  let result = kernel
    .hole(&plate(&kernel), &hole(kind, HoleDepth::Distance(6.0)))
    .unwrap();
  let cone = PI * 2.0 / 3.0 * (16.0 + 8.0 + 4.0);
  assert_near(volume(&kernel, &result), 4000.0 - cone - PI * 4.0 * 4.0);
}

#[test]
fn hole_in_a_side_face_follows_the_direction() {
  let kernel = Kernel::lock();
  let params = HoleParams {
    position: [20.0, 10.0, 5.0],
    direction: [-1.0, 0.0, 0.0],
    diameter: 2.0,
    kind: HoleKind::Simple,
    depth: HoleDepth::Distance(7.0),
  };
  let result = kernel.hole(&plate(&kernel), &params).unwrap();
  assert_near(volume(&kernel, &result), 4000.0 - PI * 7.0);
}

#[test]
fn hole_rejects_inconsistent_parameters() {
  let kernel = Kernel::lock();
  let target = plate(&kernel);
  let narrow = HoleKind::Counterbore {
    head_diameter: 3.0,
    head_depth: 2.0,
  };
  assert!(failure(kernel.hole(&target, &hole(narrow, HoleDepth::Distance(6.0)))).contains("larger than the hole"));
  let shallow = HoleKind::Counterbore {
    head_diameter: 8.0,
    head_depth: 7.0,
  };
  assert!(failure(kernel.hole(&target, &hole(shallow, HoleDepth::Distance(6.0)))).contains("deeper"));
  let flat = HoleKind::Countersink {
    head_diameter: 8.0,
    angle: 4.0,
  };
  assert!(failure(kernel.hole(&target, &hole(flat, HoleDepth::Distance(6.0)))).contains("angle"));
  let too_deep_cone = HoleKind::Countersink {
    head_diameter: 8.0,
    angle: 0.1,
  };
  assert!(failure(kernel.hole(&target, &hole(too_deep_cone, HoleDepth::Distance(6.0)))).contains("deeper"));
  assert!(failure(kernel.hole(&target, &hole(HoleKind::Simple, HoleDepth::Distance(0.0)))).contains("hole depth"));
  let mut no_diameter = hole(HoleKind::Simple, HoleDepth::Through);
  no_diameter.diameter = -1.0;
  assert!(failure(kernel.hole(&target, &no_diameter)).contains("hole diameter"));
}

#[test]
fn hole_that_misses_the_body_is_an_error() {
  let kernel = Kernel::lock();
  let mut params = hole(HoleKind::Simple, HoleDepth::Through);
  params.position = [100.0, 100.0, 10.0];
  assert!(failure(kernel.hole(&plate(&kernel), &params)).contains("does not remove"));
  let mut upwards = hole(HoleKind::Simple, HoleDepth::Through);
  upwards.position = [10.0, 10.0, 11.0];
  upwards.direction = [0.0, 0.0, 1.0];
  assert!(failure(kernel.hole(&plate(&kernel), &upwards)).contains("does not remove"));
}
