//! Sketch profiles: planar curves placed on a plane, closed wires and faces with holes.
//!
//! Curves are plain data in plane coordinates (x along `Plane::x_dir`, y along `normal x x_dir`). Gaps between
//! consecutive curves of up to 1e-6 mm are closed. Faces are always oriented along the plane normal.

use crate::bridge::ffi;
use crate::error::{KernelError, KernelResult};
use crate::lock::Kernel;
use crate::shape::Shape;

/// Largest number of points (fit or control) of one spline. Must match `kMaxSplinePoints` in `profile.cpp`.
pub const MAX_SPLINE_POINTS: usize = 100_000;
/// Largest number of curves in one wire.
pub const MAX_WIRE_CURVES: usize = 100_000;

/// A plane in 3D: origin, x direction and normal. The y direction is `normal x x_dir`. The x direction is made
/// perpendicular to the normal by the kernel; it must not be parallel to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
  pub origin: [f64; 3],
  pub x_dir: [f64; 3],
  pub normal: [f64; 3],
}

impl Plane {
  /// The XY plane, normal +Z.
  pub const XY: Self = Self {
    origin: [0.0; 3],
    x_dir: [1.0, 0.0, 0.0],
    normal: [0.0, 0.0, 1.0],
  };
  /// The XZ plane, x along +X, normal -Y (so that y runs along +Z).
  pub const XZ: Self = Self {
    origin: [0.0; 3],
    x_dir: [1.0, 0.0, 0.0],
    normal: [0.0, -1.0, 0.0],
  };
  /// The YZ plane, x along +Y, normal +X (so that y runs along +Z).
  pub const YZ: Self = Self {
    origin: [0.0; 3],
    x_dir: [0.0, 1.0, 0.0],
    normal: [1.0, 0.0, 0.0],
  };

  pub(crate) fn to_ffi(self) -> ffi::PlaneSpec {
    ffi::PlaneSpec {
      origin: self.origin,
      x_dir: self.x_dir,
      normal: self.normal,
    }
  }
}

/// A planar curve in plane coordinates (mm and radians).
#[derive(Debug, Clone, PartialEq)]
pub enum ProfileCurve {
  /// Straight segment.
  Line { start: [f64; 2], end: [f64; 2] },
  /// Full circle.
  Circle { center: [f64; 2], radius: f64 },
  /// Counter-clockwise arc from `start_angle` to `end_angle` (angles from the plane x axis).
  Arc {
    center: [f64; 2],
    radius: f64,
    start_angle: f64,
    end_angle: f64,
  },
  /// Arc through three points: from `start` over `mid` to `end`.
  ArcThroughPoints {
    start: [f64; 2],
    mid: [f64; 2],
    end: [f64; 2],
  },
  /// Full ellipse. `rotation` turns the major axis away from the plane x axis.
  Ellipse {
    center: [f64; 2],
    major_radius: f64,
    minor_radius: f64,
    rotation: f64,
  },
  /// Smooth spline through the points. `closed` makes it a periodic loop (do not repeat the first point).
  FitSpline { points: Vec<[f64; 2]>, closed: bool },
  /// B-spline from control points. `knots` is the full clamped knot vector (`control_points + degree + 1` values,
  /// first and last repeated `degree + 1` times); `None` gives a uniform clamped vector. `weights` (one per control
  /// point, all positive) makes it rational (a NURBS); `None` gives equal weights.
  ControlSpline {
    control_points: Vec<[f64; 2]>,
    degree: u32,
    knots: Option<Vec<f64>>,
    weights: Option<Vec<f64>>,
  },
}

fn flatten(points: &[[f64; 2]]) -> Vec<f64> {
  points.iter().flatten().copied().collect()
}

fn spec(kind: ffi::CurveKind, points: Vec<f64>, numbers: Vec<f64>) -> ffi::CurveSpec {
  ffi::CurveSpec {
    kind,
    points,
    numbers,
    knots: Vec::new(),
    weights: Vec::new(),
    degree: 0,
    closed: false,
  }
}

impl ProfileCurve {
  /// Encoding for the shim: `points` holds x, y pairs, `numbers` the radii and angles of the kind.
  fn to_spec(&self) -> ffi::CurveSpec {
    match self {
      Self::Line { start, end } => spec(ffi::CurveKind::Line, flatten(&[*start, *end]), Vec::new()),
      Self::Circle { center, radius } => spec(ffi::CurveKind::Circle, flatten(&[*center]), vec![*radius]),
      Self::Arc {
        center,
        radius,
        start_angle,
        end_angle,
      } => spec(
        ffi::CurveKind::Arc,
        flatten(&[*center]),
        vec![*radius, *start_angle, *end_angle],
      ),
      Self::ArcThroughPoints { start, mid, end } => spec(
        ffi::CurveKind::ThreePointArc,
        flatten(&[*start, *mid, *end]),
        Vec::new(),
      ),
      Self::Ellipse {
        center,
        major_radius,
        minor_radius,
        rotation,
      } => spec(
        ffi::CurveKind::Ellipse,
        flatten(&[*center]),
        vec![*major_radius, *minor_radius, *rotation],
      ),
      Self::FitSpline { points, closed } => ffi::CurveSpec {
        closed: *closed,
        ..spec(ffi::CurveKind::FitSpline, flatten(points), Vec::new())
      },
      Self::ControlSpline {
        control_points,
        degree,
        knots,
        weights,
      } => ffi::CurveSpec {
        degree: *degree,
        knots: knots.clone().unwrap_or_default(),
        weights: weights.clone().unwrap_or_default(),
        ..spec(ffi::CurveKind::ControlSpline, flatten(control_points), Vec::new())
      },
    }
  }
}

impl Kernel {
  /// A wire (connected chain of edges) from curves placed on `plane`. Consecutive curves must meet end to end
  /// (either direction); a gap, a branch or a curve out of order gives an error naming the curve. The wire may be
  /// open or closed.
  pub fn build_wire(&self, plane: &Plane, curves: &[ProfileCurve]) -> KernelResult<Shape> {
    if curves.len() > MAX_WIRE_CURVES {
      return Err(KernelError::new(format!(
        "a wire may have at most {MAX_WIRE_CURVES} curves"
      )));
    }
    let (first, rest) = curves
      .split_first()
      .ok_or_else(|| KernelError::new("a wire needs at least one curve"))?;
    let plane = plane.to_ffi();
    let start = Shape::from_ffi(ffi::start_wire(&plane, &first.to_spec())?);
    rest
      .iter()
      .zip(2_u32..)
      .try_fold(start, |wire, (curve, number)| -> KernelResult<Shape> {
        Ok(Shape::from_ffi(ffi::extend_wire(
          &plane,
          wire.as_ffi(),
          &curve.to_spec(),
          number,
        )?))
      })
  }

  /// A planar face from a closed `outer` wire and closed `holes` wires on the same plane (as built by
  /// [`Kernel::build_wire`]). The face is oriented along the plane normal, whatever the winding of the wires.
  /// Fails for open wires, wires off the plane, self-intersecting or overlapping loops and holes outside the outline.
  pub fn build_face(&self, plane: &Plane, outer: &Shape, holes: &[Shape]) -> KernelResult<Shape> {
    let face = Shape::from_ffi(ffi::make_face(&plane.to_ffi(), outer.as_ffi())?);
    holes.iter().try_fold(face, |face, hole| -> KernelResult<Shape> {
      Ok(Shape::from_ffi(ffi::add_face_hole(face.as_ffi(), hole.as_ffi())?))
    })
  }

  /// Shortcut for the common case: a face from the curves of an outline and of the holes.
  pub fn build_profile(
    &self,
    plane: &Plane,
    outline: &[ProfileCurve],
    holes: &[Vec<ProfileCurve>],
  ) -> KernelResult<Shape> {
    let outer = self.build_wire(plane, outline)?;
    let hole_wires = holes
      .iter()
      .map(|curves| self.build_wire(plane, curves))
      .collect::<KernelResult<Vec<_>>>()?;
    self.build_face(plane, &outer, &hole_wires)
  }
}
