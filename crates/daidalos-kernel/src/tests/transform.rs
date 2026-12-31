//! Move, scale, mirror and patterns.

use std::f64::consts::{FRAC_PI_2, PI};
use std::time::Instant;

use super::{assert_close, assert_near, failure};
use crate::{CircularPattern, Kernel, MAX_PATTERN_COUNT, RectangularPattern, Rotation, Shape};

fn lopsided_box(kernel: &Kernel) -> Shape {
  kernel.make_box(1.0, 2.0, 3.0).unwrap()
}

#[test]
fn move_translates_and_preserves_volume() {
  let kernel = Kernel::lock();
  let original = lopsided_box(&kernel);
  let moved = kernel.move_shape(&original, [10.0, -2.0, 5.0], None).unwrap();
  assert_near(kernel.volume(&moved).unwrap(), 6.0);
  let bounds = kernel.bounding_box(&moved).unwrap();
  assert_close(bounds.min, [10.0, -2.0, 5.0]);
  assert_close(bounds.max, [11.0, 0.0, 8.0]);
  assert_close(kernel.bounding_box(&original).unwrap().min, [0.0; 3]);
}

#[test]
fn move_rotates_before_translating() {
  let kernel = Kernel::lock();
  let rotation = Rotation {
    origin: [0.0; 3],
    axis: [0.0, 0.0, 1.0],
    angle: FRAC_PI_2,
  };
  let moved = kernel
    .move_shape(&lopsided_box(&kernel), [10.0, 0.0, 0.0], Some(rotation))
    .unwrap();
  let bounds = kernel.bounding_box(&moved).unwrap();
  assert_close(bounds.min, [8.0, 0.0, 0.0]);
  assert_close(bounds.max, [10.0, 1.0, 3.0]);
  assert_near(kernel.volume(&moved).unwrap(), 6.0);
}

#[test]
fn scale_multiplies_the_volume_by_the_cube() {
  let kernel = Kernel::lock();
  let scaled = kernel.scale(&lopsided_box(&kernel), [1.0, 1.0, 1.0], 2.0).unwrap();
  assert_near(kernel.volume(&scaled).unwrap(), 48.0);
  let bounds = kernel.bounding_box(&scaled).unwrap();
  assert_close(bounds.min, [-1.0, -1.0, -1.0]);
  assert_close(bounds.max, [1.0, 3.0, 5.0]);
}

#[test]
fn scale_axes_stretches_each_direction_about_the_centre() {
  let kernel = Kernel::lock();
  let scaled = kernel
    .scale_axes(&lopsided_box(&kernel), [1.0, 1.0, 1.0], [2.0, 1.0, 0.5])
    .unwrap();
  assert_near(kernel.volume(&scaled).unwrap(), 6.0);
  let bounds = kernel.bounding_box(&scaled).unwrap();
  assert_close(bounds.min, [-1.0, 0.0, 0.5]);
  assert_close(bounds.max, [1.0, 2.0, 2.0]);
}

#[test]
fn scale_axes_with_equal_factors_matches_the_uniform_scale() {
  let kernel = Kernel::lock();
  let scaled = kernel
    .scale_axes(&lopsided_box(&kernel), [1.0, 1.0, 1.0], [2.0; 3])
    .unwrap();
  assert_near(kernel.volume(&scaled).unwrap(), 48.0);
}

#[test]
fn scale_axes_turns_a_cylinder_into_a_valid_elliptic_one() {
  let kernel = Kernel::lock();
  let cylinder = kernel.make_cylinder(2.0, 5.0).unwrap();
  let scaled = kernel.scale_axes(&cylinder, [0.0; 3], [2.0, 1.0, 1.0]).unwrap();
  // the volume of the approximated surface is integrated numerically
  let volume = kernel.volume(&scaled).unwrap() / PI;
  assert!((volume - 40.0).abs() < 0.02 * 40.0, "{volume}");
  let bounds = kernel.bounding_box(&scaled).unwrap();
  assert!((bounds.max[0] - 4.0).abs() < 1e-3 && (bounds.max[1] - 2.0).abs() < 1e-3);
}

#[test]
fn scale_axes_of_a_cylinder_keeps_the_caps_planar_and_the_side_curved() {
  let kernel = Kernel::lock();
  let cylinder = kernel.make_cylinder(2.0, 5.0).unwrap();
  let scaled = kernel.scale_axes(&cylinder, [0.0; 3], [2.0, 1.0, 1.0]).unwrap();
  let faces = kernel.face_infos(&scaled).unwrap();
  let planes = faces
    .iter()
    .filter(|face| face.surface == crate::SurfaceKind::Plane)
    .count();
  assert_eq!(faces.len(), 3, "{faces:?}");
  assert_eq!(planes, 2, "the two caps are planes, the side is not: {faces:?}");
}

#[test]
fn scale_axes_keeps_the_flat_faces_of_a_box_planar_with_outward_normals() {
  let kernel = Kernel::lock();
  let scaled = kernel
    .scale_axes(&lopsided_box(&kernel), [1.0, 1.0, 1.0], [2.0, 3.0, 0.5])
    .unwrap();
  let faces = kernel.face_infos(&scaled).unwrap();
  assert_eq!(faces.len(), 6);
  let middle = [0.0, 1.0, 1.25];
  for face in faces {
    assert_eq!(face.surface, crate::SurfaceKind::Plane);
    let outward: f64 = (0..3).map(|i| face.normal[i] * (face.centroid[i] - middle[i])).sum();
    assert!(outward > 0.0, "{face:?}");
  }
  assert_near(kernel.volume(&scaled).unwrap(), 6.0 * 3.0);
}

#[test]
fn scale_axes_refuses_bad_factors() {
  let kernel = Kernel::lock();
  let shape = lopsided_box(&kernel);
  for factors in [[0.0, 1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, f64::NAN]] {
    assert!(failure(kernel.scale_axes(&shape, [0.0; 3], factors)).contains("scale factor"));
  }
}

#[test]
fn mirror_flips_the_shape_and_keeps_a_positive_volume() {
  let kernel = Kernel::lock();
  let mirrored = kernel
    .mirror(&lopsided_box(&kernel), [0.0; 3], [1.0, 0.0, 0.0])
    .unwrap();
  assert_near(kernel.volume(&mirrored).unwrap(), 6.0);
  let bounds = kernel.bounding_box(&mirrored).unwrap();
  assert_close(bounds.min, [-1.0, 0.0, 0.0]);
  assert_close(bounds.max, [0.0, 2.0, 3.0]);
}

fn grid(count_a: usize, count_b: usize) -> RectangularPattern {
  RectangularPattern {
    direction_a: [2.0, 0.0, 0.0],
    count_a,
    spacing_a: 5.0,
    direction_b: [0.0, 1.0, 0.0],
    count_b,
    spacing_b: 4.0,
  }
}

#[test]
fn rectangular_pattern_places_copies_on_a_grid() {
  let kernel = Kernel::lock();
  let unit = kernel.make_box(1.0, 1.0, 1.0).unwrap();
  let copies = kernel.rectangular_pattern(&unit, &grid(3, 2)).unwrap();
  assert_eq!(copies.len(), 6);
  let origins: Vec<[f64; 3]> = copies
    .iter()
    .map(|copy| kernel.bounding_box(copy).unwrap().min)
    .collect();
  assert_close(origins[0], [0.0, 0.0, 0.0]);
  assert_close(origins[1], [0.0, 4.0, 0.0]);
  assert_close(origins[2], [5.0, 0.0, 0.0]);
  assert_close(origins[5], [10.0, 4.0, 0.0]);
  let fused = kernel.fuse_all(&copies).unwrap();
  assert_near(kernel.volume(&fused).unwrap(), 6.0);
  let bounds = kernel.bounding_box(&fused).unwrap();
  assert_close(bounds.max, [11.0, 5.0, 1.0]);
}

#[test]
fn circular_pattern_spreads_copies_around_the_axis() {
  let kernel = Kernel::lock();
  let unit = kernel
    .move_shape(&kernel.make_box(1.0, 1.0, 1.0).unwrap(), [10.0, 0.0, 0.0], None)
    .unwrap();
  let full = CircularPattern {
    axis_origin: [0.0; 3],
    axis_direction: [0.0, 0.0, 1.0],
    count: 4,
    angle: 2.0 * PI,
  };
  let copies = kernel.circular_pattern(&unit, &full).unwrap();
  assert_eq!(copies.len(), 4);
  let second = kernel.bounding_box(&copies[1]).unwrap();
  assert_close(second.min, [-1.0, 10.0, 0.0]);
  assert_close(second.max, [0.0, 11.0, 1.0]);
  assert_near(kernel.volume(&kernel.fuse_all(&copies).unwrap()).unwrap(), 4.0);
}

#[test]
fn partial_circular_pattern_ends_on_the_angle() {
  let kernel = Kernel::lock();
  let unit = kernel
    .move_shape(&kernel.make_box(1.0, 1.0, 1.0).unwrap(), [10.0, 0.0, 0.0], None)
    .unwrap();
  let half = CircularPattern {
    axis_origin: [0.0; 3],
    axis_direction: [0.0, 0.0, 1.0],
    count: 3,
    angle: PI,
  };
  let copies = kernel.circular_pattern(&unit, &half).unwrap();
  let last = kernel.bounding_box(&copies[2]).unwrap();
  assert_close(last.min, [-11.0, -1.0, 0.0]);
  assert_close(last.max, [-10.0, 0.0, 1.0]);
}

#[test]
fn invalid_patterns_are_rejected() {
  let kernel = Kernel::lock();
  let unit = kernel.make_box(1.0, 1.0, 1.0).unwrap();
  assert!(kernel.rectangular_pattern(&unit, &grid(0, 1)).is_err());
  assert!(
    kernel
      .rectangular_pattern(&unit, &grid(MAX_PATTERN_COUNT + 1, 1))
      .is_err()
  );
  assert!(failure(kernel.rectangular_pattern(&unit, &grid(100, 100))).contains("total"));
  let zero_direction = RectangularPattern {
    direction_a: [0.0; 3],
    ..grid(2, 1)
  };
  assert!(kernel.rectangular_pattern(&unit, &zero_direction).is_err());
  let infinite = RectangularPattern {
    spacing_a: f64::INFINITY,
    ..grid(2, 1)
  };
  assert!(kernel.rectangular_pattern(&unit, &infinite).is_err());
  let circular = CircularPattern {
    axis_origin: [0.0; 3],
    axis_direction: [0.0, 0.0, 1.0],
    count: 3,
    angle: 0.0,
  };
  assert!(kernel.circular_pattern(&unit, &circular).is_err());
  let too_far = CircularPattern { angle: 7.0, ..circular };
  assert!(kernel.circular_pattern(&unit, &too_far).is_err());
  let no_axis = CircularPattern {
    axis_direction: [0.0; 3],
    angle: PI,
    ..circular
  };
  assert!(kernel.circular_pattern(&unit, &no_axis).is_err());
  assert!(failure(kernel.fuse_all(&[])).contains("nothing"));
}

#[test]
fn invalid_transforms_are_rejected() {
  let kernel = Kernel::lock();
  let unit = lopsided_box(&kernel);
  for factor in [0.0, -1.0, f64::NAN, f64::INFINITY] {
    assert!(kernel.scale(&unit, [0.0; 3], factor).is_err(), "{factor}");
  }
  assert!(kernel.scale(&unit, [f64::NAN, 0.0, 0.0], 2.0).is_err());
  assert!(kernel.mirror(&unit, [0.0; 3], [0.0; 3]).is_err());
  assert!(kernel.move_shape(&unit, [f64::NAN, 0.0, 0.0], None).is_err());
  assert!(kernel.move_shape(&unit, [1e12, 0.0, 0.0], None).is_err());
  let spin = Rotation {
    origin: [0.0; 3],
    axis: [0.0; 3],
    angle: 1.0,
  };
  assert!(kernel.move_shape(&unit, [0.0; 3], Some(spin)).is_err());
  let nan_spin = Rotation {
    angle: f64::NAN,
    ..spin
  };
  assert!(kernel.move_shape(&unit, [0.0; 3], Some(nan_spin)).is_err());
}

fn box_grid(kernel: &Kernel, count_a: usize, count_b: usize) -> (Shape, Vec<Shape>) {
  let unit = kernel.make_box(1.0, 1.0, 1.0).unwrap();
  let grid = RectangularPattern {
    direction_a: [1.0, 0.0, 0.0],
    count_a,
    spacing_a: 1.0,
    direction_b: [0.0, 1.0, 0.0],
    count_b,
    spacing_b: 1.0,
  };
  let copies = kernel.rectangular_pattern(&unit, &grid).unwrap();
  (unit, copies)
}

#[test]
fn fusing_a_hundred_copies_is_one_fast_operation() {
  let kernel = Kernel::lock();
  let (_, copies) = box_grid(&kernel, 10, 10);
  let started = Instant::now();
  let fused = kernel.fuse_all(&copies).unwrap();
  assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
  assert_near(kernel.volume(&fused).unwrap(), 100.0);
}

#[test]
fn fusing_the_largest_pattern_finishes_in_seconds() {
  let kernel = Kernel::lock();
  let (_, copies) = box_grid(&kernel, 40, 25);
  assert_eq!(copies.len(), MAX_PATTERN_COUNT);
  let started = Instant::now();
  let fused = kernel.fuse_all(&copies).unwrap();
  assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
  assert_near(kernel.volume(&fused).unwrap(), 1000.0);
}

#[test]
fn fusing_one_shape_returns_a_copy() {
  let kernel = Kernel::lock();
  let unit = kernel.make_box(1.0, 2.0, 3.0).unwrap();
  let copy = kernel.fuse_all(std::slice::from_ref(&unit)).unwrap();
  assert_near(kernel.volume(&copy).unwrap(), 6.0);
}
