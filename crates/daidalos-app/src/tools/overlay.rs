//! Geometry a tool draws over the viewport: polylines, points and text labels, anchored in the model (world or
//! sketch coordinates) or on the screen. The viewport side projects and paints them (`paint.rs`).

use daidalos_kernel::Plane;
use glam::{DVec3, Vec2, Vec3};

/// A plane with a 2D coordinate system (mm), for sketch tools and for drawing in a sketch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SketchFrame {
  pub origin: DVec3,
  /// The direction of the sketch's x axis (unit).
  pub x: DVec3,
  /// The direction of the sketch's y axis (unit).
  pub y: DVec3,
}

impl SketchFrame {
  /// The frame of a kernel plane: x along `x_dir`, y along `normal x x_dir` as the kernel lifts sketches.
  pub fn from_plane(plane: &Plane) -> Self {
    let (origin, x, normal) = (
      DVec3::from(plane.origin),
      DVec3::from(plane.x_dir),
      DVec3::from(plane.normal),
    );
    Self {
      origin,
      x,
      y: normal.cross(x),
    }
  }

  pub fn normal(&self) -> DVec3 {
    self.x.cross(self.y)
  }

  /// A camera pose rotation that looks at the plane from its normal side with x to the right and y up.
  pub fn view_orientation(&self) -> glam::Quat {
    let (x, y, z) = (self.x.as_vec3(), self.y.as_vec3(), self.normal().as_vec3());
    glam::Quat::from_mat3(&glam::Mat3::from_cols(x, y, z))
  }

  /// The point (u, v) of the plane in space.
  pub fn to_world(self, u: f64, v: f64) -> DVec3 {
    self.origin + self.x * u + self.y * v
  }

  /// The coordinates (u, v) of a point of space seen in the plane (its distance from the plane is dropped).
  pub fn local_of(self, point: DVec3) -> (f64, f64) {
    let local = point - self.origin;
    (local.dot(self.x), local.dot(self.y))
  }

  /// Where a ray meets the plane, as (u, v). `None` ("no intersection") when the ray is nearly parallel to the plane
  /// (the angle between them is under about 0.06 degrees), points away from it, or would meet it further than
  /// `MAX_REACH` from the origin of the plane.
  pub fn intersect(&self, origin: Vec3, direction: Vec3) -> Option<(f64, f64)> {
    let origin = origin.as_dvec3();
    let direction = direction.as_dvec3().try_normalize()?;
    let normal = self.normal();
    let cosine = normal.dot(direction);
    if cosine.abs() < MIN_INCIDENCE {
      return None;
    }
    let t = normal.dot(self.origin - origin) / cosine;
    if t < 0.0 {
      return None;
    }
    let local = origin + direction * t - self.origin;
    let (u, v) = (local.dot(self.x), local.dot(self.y));
    (u.is_finite() && v.is_finite() && u.abs() <= MAX_REACH && v.abs() <= MAX_REACH).then_some((u, v))
  }
}

/// The sine of the smallest angle between a ray and the plane that still counts as a hit (about 0.06 degrees).
const MIN_INCIDENCE: f64 = 1e-3;
/// The furthest a ray may meet the plane from its origin, in mm.
pub const MAX_REACH: f64 = 1e6;

/// Where an overlay item is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
  World(Vec3),
  /// A point (u, v) in a sketch plane.
  Sketch {
    frame: SketchFrame,
    u: f64,
    v: f64,
  },
  /// Pixels of the viewport (top left is 0, 0).
  Screen(Vec2),
}

impl Anchor {
  /// The point in space, for the anchors that have one.
  pub fn world(&self) -> Option<Vec3> {
    match self {
      Self::World(point) => Some(*point),
      Self::Sketch { frame, u, v } => Some(frame.to_world(*u, *v).as_vec3()),
      Self::Screen(_) => None,
    }
  }
}

/// How an item is drawn: colour, width and dashes (`paint.rs` has the table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
  /// The accent colour.
  Normal,
  /// Something is wrong (the preview failed).
  Error,
  /// A sketch that is not being edited: thin and muted.
  Sketch,
  /// The curves of the sketch being edited.
  Active,
  /// Construction geometry: dashed.
  Construction,
  /// Under the pointer.
  Hover,
  /// Selected.
  Selected,
  /// The rubber band of a tool that is drawing.
  Preview,
  /// A thin dashed helper line (an alignment the pointer snapped to).
  Guide,
  /// A grid line, and every fifth one.
  Grid,
  GridMajor,
  /// The axes of the sketch plane (x, then y).
  AxisX,
  AxisY,
  /// A fully constrained part of a sketch (T-36): green.
  Fixed,
  /// Constraints that contradict each other, and what they constrain: red.
  Conflict,
  /// A constraint that repeats what the others already say: orange.
  Redundant,
  /// Dimension lines, arrows and their labels.
  Dimension,
  /// Geometry of bodies projected into the sketch (T-37): violet, dash-dot, not editable.
  Projected,
  /// What a tool is about to remove (the part a trim cuts away): thick, red, dashed.
  Removal,
}

/// The symbol of a constraint glyph (`paint.rs` draws it with cairo; `sketching/glyphs.rs` places it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlyphKind {
  Coincident,
  Horizontal,
  Vertical,
  Parallel,
  Perpendicular,
  Tangent,
  Equal,
  Concentric,
  Midpoint,
  Symmetric,
  Fix,
}

/// What a text box of the typed sizes holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldState {
  /// The live value from the pointer (or the element); it is replaced as soon as something is typed.
  Live,
  /// The text that was typed.
  Typed,
  /// The text that was typed cannot be used; the reason is shown under the boxes.
  Error(String),
}

/// One text box of the typed sizes (T-144): its name, what it shows and whether it receives the typing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldBox {
  pub label: String,
  pub text: String,
  pub state: FieldState,
  pub active: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OverlayItem {
  Polyline {
    points: Vec<Anchor>,
    closed: bool,
    stroke: Stroke,
  },
  Point {
    at: Anchor,
    stroke: Stroke,
  },
  /// A ring around a point, `radius` in pixels (the snap marker).
  Circle {
    at: Anchor,
    radius: f32,
    stroke: Stroke,
  },
  Label {
    at: Anchor,
    text: String,
    stroke: Stroke,
  },
  /// A row of framed text boxes (the typed sizes) next to the anchor; the active one shows the cursor while `cursor` is
  /// on (it blinks).
  Fields {
    at: Anchor,
    boxes: Vec<FieldBox>,
    cursor: bool,
  },
  /// Text centred on its anchor, in a small box (the value of a dimension).
  Tag {
    at: Anchor,
    text: String,
    stroke: Stroke,
  },
  /// A curve in a sketch plane (the frame is stored once, not per point): the curves of a sketch.
  Curve {
    frame: SketchFrame,
    points: Vec<(f64, f64)>,
    stroke: Stroke,
  },
  /// A translucent region in a sketch plane: every ring is a closed loop, filled with the even-odd rule (so a ring inside
  /// another one is a hole). Profiles of a sketch.
  Fill {
    frame: SketchFrame,
    rings: Vec<Vec<(f64, f64)>>,
    stroke: Stroke,
  },
  /// A circular arc in a sketch plane, in sketch units: the centre, the radius, the start angle and the sweep (counter-clockwise
  /// when positive), drawn as a curve. Angle dimensions.
  Arc {
    frame: SketchFrame,
    center: (f64, f64),
    radius: f64,
    start: f64,
    sweep: f64,
    stroke: Stroke,
  },
  /// A small symbol (a constraint glyph) next to a point, `offset` pixels away from it (x right, y down).
  Glyph {
    at: Anchor,
    glyph: GlyphKind,
    offset: (f32, f32),
    stroke: Stroke,
  },
  /// Dims everything drawn below (the model while a sketch is edited).
  Veil,
  /// The grid of a sketch plane: lines every `spacing` mm over `bounds` (u min, v min, u max, v max), as far as the
  /// viewport shows the plane.
  Grid {
    frame: SketchFrame,
    spacing: f64,
    bounds: (f64, f64, f64, f64),
  },
}

/// Where an item is on the screen, given how the viewport projects points (`None`: behind the camera).
pub fn screen_position(anchor: &Anchor, project: &dyn Fn(Vec3) -> Option<Vec2>) -> Option<Vec2> {
  match anchor {
    Anchor::Screen(at) => Some(*at),
    other => project(other.world()?),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn xy() -> SketchFrame {
    SketchFrame::from_plane(&Plane::XY)
  }

  #[test]
  fn the_frame_of_a_plane_lifts_points_like_the_kernel() {
    let xz = SketchFrame::from_plane(&Plane::XZ);
    assert_eq!(xz.to_world(2.0, 3.0), DVec3::new(2.0, 0.0, 3.0));
    assert_eq!(xy().to_world(2.0, 3.0), DVec3::new(2.0, 3.0, 0.0));
    assert_eq!(xy().normal(), DVec3::Z);
  }

  #[test]
  fn a_ray_meets_the_plane_where_the_geometry_says() {
    let hit = xy().intersect(Vec3::new(1.0, 2.0, 10.0), Vec3::new(0.0, 0.0, -1.0));
    assert_eq!(hit, Some((1.0, 2.0)));
    let slanted = xy().intersect(Vec3::new(0.0, 0.0, 10.0), Vec3::new(1.0, 0.0, -1.0));
    let (u, v) = slanted.unwrap();
    assert!((u - 10.0).abs() < 1e-9 && v.abs() < 1e-9);
  }

  /// Every plane the sketch tool can meet: the origin planes, a bottom face (normal -z), a rotated face and a face
  /// that is off the origin. A ray from an eye through the point (u, v) of the plane must give back (u, v).
  fn frames() -> Vec<SketchFrame> {
    let rotated = Plane {
      origin: [5.0, -3.0, 2.0],
      x_dir: [0.0, 1.0, 0.0],
      normal: [0.6, 0.0, 0.8],
    };
    let bottom = Plane {
      origin: [10.0, 20.0, 0.0],
      x_dir: [1.0, 0.0, 0.0],
      normal: [0.0, 0.0, -1.0],
    };
    [Plane::XY, Plane::XZ, Plane::YZ, bottom, rotated]
      .iter()
      .map(SketchFrame::from_plane)
      .collect()
  }

  #[test]
  fn a_ray_through_a_point_of_any_plane_gives_that_point_back() {
    let eyes = [Vec3::new(30.0, -40.0, 50.0), Vec3::new(-20.0, 15.0, -35.0)];
    for frame in frames() {
      for eye in eyes {
        for uv in [(0.0, 0.0), (12.5, -7.0), (-30.0, 22.0)] {
          let target = frame.to_world(uv.0, uv.1).as_vec3();
          let (u, v) = frame.intersect(eye, target - eye).expect("a hit");
          assert!(
            (u - uv.0).abs() < 1e-3 && (v - uv.1).abs() < 1e-3,
            "{frame:?} {uv:?} -> {u} {v}"
          );
        }
      }
    }
  }

  #[test]
  fn a_ray_that_is_nearly_parallel_or_meets_the_plane_absurdly_far_away_is_no_intersection() {
    let frame = xy();
    let grazing = Vec3::new(1.0, 0.0, -0.0005);
    assert_eq!(frame.intersect(Vec3::new(0.0, 0.0, 1.0), grazing), None);
    assert_eq!(frame.intersect(Vec3::new(0.0, 0.0, 1.0), Vec3::ZERO), None);
    let far = frame.intersect(Vec3::new(0.0, 0.0, 10_000.0), Vec3::new(1.0, 0.0, -0.0011));
    assert_eq!(far, None, "9 km away is beyond the reach");
    let near = frame.intersect(Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, -0.05));
    assert!(near.is_some_and(|(u, _)| (u - 20.0).abs() < 1e-6));
    assert_eq!(
      frame.intersect(Vec3::new(f32::MAX, 0.0, 1.0), Vec3::new(1.0, 0.0, -0.5)),
      None
    );
  }

  #[test]
  fn a_parallel_ray_or_one_pointing_away_misses() {
    assert_eq!(xy().intersect(Vec3::new(0.0, 0.0, 5.0), Vec3::X), None);
    assert_eq!(xy().intersect(Vec3::new(0.0, 0.0, 5.0), Vec3::Z), None);
  }

  #[test]
  fn anchors_project_or_stay_on_the_screen() {
    let project = |point: Vec3| Some(Vec2::new(point.x, point.y) * 2.0);
    let sketch = Anchor::Sketch {
      frame: xy(),
      u: 3.0,
      v: 4.0,
    };
    assert_eq!(screen_position(&sketch, &project), Some(Vec2::new(6.0, 8.0)));
    assert_eq!(
      screen_position(&Anchor::Screen(Vec2::new(5.0, 6.0)), &project),
      Some(Vec2::new(5.0, 6.0))
    );
    assert_eq!(screen_position(&Anchor::World(Vec3::ONE), &|_| None), None);
  }
}
