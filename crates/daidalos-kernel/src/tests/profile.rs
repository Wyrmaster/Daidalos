//! Wire and face building.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use super::{assert_close, assert_near, failure};
use crate::{Kernel, MAX_SPLINE_POINTS, MAX_WIRE_CURVES, Plane, ProfileCurve, Shape};

pub(super) fn line(start: [f64; 2], end: [f64; 2]) -> ProfileCurve {
  ProfileCurve::Line { start, end }
}

/// Counter-clockwise rectangle from `(x0, y0)` to `(x1, y1)`.
pub(super) fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<ProfileCurve> {
  vec![
    line([x0, y0], [x1, y0]),
    line([x1, y0], [x1, y1]),
    line([x1, y1], [x0, y1]),
    line([x0, y1], [x0, y0]),
  ]
}

pub(super) fn circle(x: f64, y: f64, radius: f64) -> Vec<ProfileCurve> {
  vec![ProfileCurve::Circle { center: [x, y], radius }]
}

fn face(kernel: &Kernel, curves: &[ProfileCurve]) -> Shape {
  kernel.build_profile(&Plane::XY, curves, &[]).unwrap()
}

fn area(kernel: &Kernel, curves: &[ProfileCurve]) -> f64 {
  kernel.area(&face(kernel, curves)).unwrap()
}

#[test]
fn rectangle_face_has_the_expected_area() {
  let kernel = Kernel::lock();
  assert_near(area(&kernel, &rectangle(0.0, 0.0, 3.0, 2.0)), 6.0);
}

#[test]
fn clockwise_outline_gives_the_same_face() {
  let kernel = Kernel::lock();
  let mut curves = rectangle(0.0, 0.0, 3.0, 2.0);
  curves.reverse();
  let curves: Vec<_> = curves
    .into_iter()
    .map(|curve| match curve {
      ProfileCurve::Line { start, end } => line(end, start),
      other => other,
    })
    .collect();
  assert_near(area(&kernel, &curves), 6.0);
}

#[test]
fn circle_face_area_is_pi_r_squared() {
  let kernel = Kernel::lock();
  assert_near(area(&kernel, &circle(1.0, 2.0, 2.5)), PI * 2.5 * 2.5);
}

#[test]
fn holes_are_subtracted_from_the_area() {
  let kernel = Kernel::lock();
  let profile = kernel
    .build_profile(
      &Plane::XY,
      &rectangle(0.0, 0.0, 10.0, 10.0),
      &[circle(5.0, 5.0, 2.0), rectangle(1.0, 1.0, 2.0, 2.0)],
    )
    .unwrap();
  assert_near(kernel.area(&profile).unwrap(), 100.0 - 4.0 * PI - 1.0);
}

#[test]
fn half_disc_from_arc_and_line() {
  let kernel = Kernel::lock();
  let curves = [
    ProfileCurve::Arc {
      center: [0.0, 0.0],
      radius: 2.0,
      start_angle: 0.0,
      end_angle: PI,
    },
    line([-2.0, 0.0], [2.0, 0.0]),
  ];
  assert_near(area(&kernel, &curves), PI * 2.0);
}

#[test]
fn arc_angles_wrap_around() {
  let kernel = Kernel::lock();
  let curves = [
    ProfileCurve::Arc {
      center: [0.0, 0.0],
      radius: 1.0,
      start_angle: 3.0 * FRAC_PI_2,
      end_angle: FRAC_PI_2 + 2.0 * PI,
    },
    line([0.0, 1.0], [0.0, -1.0]),
  ];
  assert_near(area(&kernel, &curves), FRAC_PI_2);
}

#[test]
fn three_point_arc_makes_a_half_disc() {
  let kernel = Kernel::lock();
  let curves = [
    ProfileCurve::ArcThroughPoints {
      start: [2.0, 0.0],
      mid: [0.0, 2.0],
      end: [-2.0, 0.0],
    },
    line([-2.0, 0.0], [2.0, 0.0]),
  ];
  assert_near(area(&kernel, &curves), 2.0 * PI);
}

#[test]
fn ellipse_face_area_is_pi_a_b() {
  let kernel = Kernel::lock();
  for (major, minor) in [(3.0, 2.0), (2.0, 3.0)] {
    let curve = ProfileCurve::Ellipse {
      center: [1.0, 1.0],
      major_radius: major,
      minor_radius: minor,
      rotation: 0.3,
    };
    assert_near(area(&kernel, &[curve]), PI * 6.0);
  }
}

#[test]
fn swapped_ellipse_radii_turn_the_ellipse_a_quarter() {
  let kernel = Kernel::lock();
  let curve = ProfileCurve::Ellipse {
    center: [0.0, 0.0],
    major_radius: 2.0,
    minor_radius: 3.0,
    rotation: 0.0,
  };
  let bounds = kernel.bounding_box(&face(&kernel, &[curve])).unwrap();
  assert_close(bounds.size(), [4.0, 6.0, 0.0]);
}

#[test]
fn control_point_spline_encloses_a_parabola_segment() {
  let kernel = Kernel::lock();
  let curves = [
    ProfileCurve::ControlSpline {
      control_points: vec![[0.0, 0.0], [1.0, 2.0], [2.0, 0.0]],
      degree: 2,
      knots: None,
      weights: None,
    },
    line([2.0, 0.0], [0.0, 0.0]),
  ];
  assert_near(area(&kernel, &curves), 4.0 / 3.0);
}

#[test]
fn weighted_control_points_make_a_quarter_circle() {
  let kernel = Kernel::lock();
  let curves = [
    ProfileCurve::ControlSpline {
      control_points: vec![[1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
      degree: 2,
      knots: Some(vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
      weights: Some(vec![1.0, FRAC_PI_4.cos(), 1.0]),
    },
    line([0.0, 1.0], [0.0, 0.0]),
    line([0.0, 0.0], [1.0, 0.0]),
  ];
  assert_near(area(&kernel, &curves), PI / 4.0);
}

#[test]
fn closed_fit_spline_is_a_valid_loop() {
  let kernel = Kernel::lock();
  let curve = ProfileCurve::FitSpline {
    points: vec![[2.0, 0.0], [0.0, 2.0], [-2.0, 0.0], [0.0, -2.0]],
    closed: true,
  };
  let spline_area = area(&kernel, &[curve]);
  assert!(
    spline_area > 0.8 * PI * 4.0 && spline_area < 1.2 * PI * 4.0,
    "{spline_area}"
  );
}

#[test]
fn open_fit_spline_closed_with_a_line() {
  let kernel = Kernel::lock();
  let curves = [
    ProfileCurve::FitSpline {
      points: vec![[0.0, 0.0], [1.0, 1.0], [2.0, 1.0], [3.0, 0.0]],
      closed: false,
    },
    line([3.0, 0.0], [0.0, 0.0]),
  ];
  assert!(area(&kernel, &curves) > 1.0);
}

#[test]
fn curves_may_be_given_in_either_direction() {
  let kernel = Kernel::lock();
  let mut curves = rectangle(0.0, 0.0, 2.0, 2.0);
  curves[1] = line([2.0, 2.0], [2.0, 0.0]);
  assert_near(area(&kernel, &curves), 4.0);
}

#[test]
fn tiny_gaps_are_closed_and_large_ones_reported() {
  let kernel = Kernel::lock();
  let mut curves = rectangle(0.0, 0.0, 2.0, 2.0);
  curves[1] = line([2.0 + 5e-7, 0.0], [2.0, 2.0]);
  assert_near(area(&kernel, &curves), 4.0);
  curves[1] = line([2.5, 0.0], [2.0, 2.0]);
  let message = failure(kernel.build_wire(&Plane::XY, &curves));
  assert!(
    message.contains("curve 2") && message.contains("does not connect"),
    "{message}"
  );
}

#[test]
fn open_outline_is_rejected_with_a_clear_message() {
  let kernel = Kernel::lock();
  let mut curves = rectangle(0.0, 0.0, 2.0, 2.0);
  curves.pop();
  let wire = kernel.build_wire(&Plane::XY, &curves).unwrap();
  let message = failure(kernel.build_face(&Plane::XY, &wire, &[]));
  assert!(message.contains("open"), "{message}");
}

#[test]
fn open_hole_is_rejected() {
  let kernel = Kernel::lock();
  let outer = kernel.build_wire(&Plane::XY, &rectangle(0.0, 0.0, 10.0, 10.0)).unwrap();
  let mut open = rectangle(1.0, 1.0, 2.0, 2.0);
  open.pop();
  let hole = kernel.build_wire(&Plane::XY, &open).unwrap();
  let message = failure(kernel.build_face(&Plane::XY, &outer, &[hole]));
  assert!(message.contains("hole") && message.contains("open"), "{message}");
}

#[test]
fn self_intersecting_outline_is_rejected() {
  let kernel = Kernel::lock();
  let bow_tie = [
    line([0.0, 0.0], [2.0, 2.0]),
    line([2.0, 2.0], [2.0, 0.0]),
    line([2.0, 0.0], [0.0, 2.0]),
    line([0.0, 2.0], [0.0, 0.0]),
  ];
  let message = failure(kernel.build_profile(&Plane::XY, &bow_tie, &[]));
  assert!(message.contains("intersect"), "{message}");
}

#[test]
fn hole_outside_or_across_the_outline_is_rejected() {
  let kernel = Kernel::lock();
  let outline = rectangle(0.0, 0.0, 10.0, 10.0);
  for hole in [circle(20.0, 20.0, 1.0), circle(10.0, 5.0, 2.0)] {
    let message = failure(kernel.build_profile(&Plane::XY, &outline, &[hole]));
    assert!(message.contains("invalid"), "{message}");
  }
}

#[test]
fn wire_off_the_plane_is_rejected() {
  let kernel = Kernel::lock();
  let raised = Plane {
    origin: [0.0, 0.0, 5.0],
    ..Plane::XY
  };
  let wire = kernel.build_wire(&raised, &rectangle(0.0, 0.0, 2.0, 2.0)).unwrap();
  let message = failure(kernel.build_face(&Plane::XY, &wire, &[]));
  assert!(message.contains("plane"), "{message}");
  assert!(kernel.build_face(&raised, &wire, &[]).is_ok());
}

#[test]
fn tilted_plane_places_the_profile_in_3d() {
  let kernel = Kernel::lock();
  let plane = Plane {
    origin: [1.0, 2.0, 3.0],
    ..Plane::YZ
  };
  let profile = kernel
    .build_profile(&plane, &rectangle(0.0, 0.0, 2.0, 4.0), &[])
    .unwrap();
  let bounds = kernel.bounding_box(&profile).unwrap();
  assert_close(bounds.min, [1.0, 2.0, 3.0]);
  assert_close(bounds.max, [1.0, 4.0, 7.0]);
}

#[test]
fn invalid_curves_are_rejected() {
  let kernel = Kernel::lock();
  let bad = [
    line([0.0, 0.0], [0.0, 0.0]),
    line([0.0, f64::NAN], [1.0, 0.0]),
    line([0.0, 0.0], [f64::INFINITY, 0.0]),
    circle(0.0, 0.0, 0.0).remove(0),
    circle(0.0, 0.0, -1.0).remove(0),
    ProfileCurve::Arc {
      center: [0.0, 0.0],
      radius: 1.0,
      start_angle: 1.0,
      end_angle: 1.0,
    },
    ProfileCurve::ArcThroughPoints {
      start: [0.0, 0.0],
      mid: [1.0, 0.0],
      end: [2.0, 0.0],
    },
    ProfileCurve::FitSpline {
      points: vec![[0.0, 0.0]],
      closed: false,
    },
    ProfileCurve::FitSpline {
      points: vec![[0.0, 0.0], [0.0, 0.0], [1.0, 1.0]],
      closed: false,
    },
  ];
  for curve in bad {
    let message = failure(kernel.build_wire(&Plane::XY, std::slice::from_ref(&curve)));
    assert!(message.starts_with("curve 1"), "{curve:?}: {message}");
  }
  assert!(failure(kernel.build_wire(&Plane::XY, &[])).contains("at least one"));
}

#[test]
fn invalid_splines_are_rejected() {
  let kernel = Kernel::lock();
  let spline = |degree, knots, weights| ProfileCurve::ControlSpline {
    control_points: vec![[0.0, 0.0], [1.0, 2.0], [2.0, 0.0]],
    degree,
    knots,
    weights,
  };
  for curve in [
    spline(0, None, None),
    spline(3, None, None),
    spline(2, Some(vec![0.0, 0.0, 1.0, 1.0]), None),
    spline(2, Some(vec![0.0, 0.0, 0.0, 1.0, 1.0, 0.5]), None),
    spline(2, Some(vec![0.0, 0.0, 0.5, 1.0, 1.0, 1.0]), None),
    spline(2, None, Some(vec![1.0, 1.0])),
    spline(2, None, Some(vec![1.0, -1.0, 1.0])),
  ] {
    assert!(
      kernel.build_wire(&Plane::XY, std::slice::from_ref(&curve)).is_err(),
      "{curve:?}"
    );
  }
}

#[test]
fn invalid_planes_are_rejected() {
  let kernel = Kernel::lock();
  let curves = rectangle(0.0, 0.0, 1.0, 1.0);
  for plane in [
    Plane {
      x_dir: [0.0, 0.0, 2.0],
      ..Plane::XY
    },
    Plane {
      normal: [0.0; 3],
      ..Plane::XY
    },
    Plane {
      origin: [f64::NAN, 0.0, 0.0],
      ..Plane::XY
    },
  ] {
    assert!(kernel.build_wire(&plane, &curves).is_err(), "{plane:?}");
  }
}

#[test]
fn spline_and_wire_sizes_are_capped() {
  let kernel = Kernel::lock();
  let too_many = MAX_SPLINE_POINTS + 1;
  let fit = ProfileCurve::FitSpline {
    points: vec![[0.0, 0.0]; too_many],
    closed: false,
  };
  let control = ProfileCurve::ControlSpline {
    control_points: vec![[0.0, 0.0]; too_many],
    degree: 2,
    knots: None,
    weights: None,
  };
  for curve in [fit, control] {
    let message = failure(kernel.build_wire(&Plane::XY, &[curve]));
    assert!(message.contains("at most 100000 points"), "{message}");
  }
  let lines = vec![line([0.0, 0.0], [1.0, 0.0]); MAX_WIRE_CURVES + 1];
  let message = failure(kernel.build_wire(&Plane::XY, &lines));
  assert!(message.contains("at most 100000 curves"), "{message}");
}
