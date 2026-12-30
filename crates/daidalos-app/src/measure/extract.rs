//! From the viewport selection to the things the measure tool calculates with: the tessellation of the selected
//! faces, edges and bodies, read as plain data. Two solid bodies are measured with the kernel (exact).

use std::sync::Arc;

use daidalos_kernel::Kernel;
use daidalos_model::document::{BodyId, GeometryKind};
use daidalos_model::rebuild::Model;
use glam::{DVec3, Vec3};

use super::geom::{Closest, Triangle};
use super::report::{Measurement, measure};
use super::shape::{Accuracy, Curve, Distance, Shape3, Surface, fit_circle, fit_cylinder};
use super::sketch::sketch_thing;
use crate::viewport::geometry::{BodyGeometry, Mark};
use crate::viewport::selection::SelectionItem;

/// At most this many vertices of a curved face are used to find its radius.
const MAX_SAMPLES: usize = 96;

fn dvec(point: [f32; 3]) -> DVec3 {
  Vec3::from_array(point).as_dvec3()
}

fn triangle(corners: [Vec3; 3]) -> Triangle {
  corners.map(|corner| corner.as_dvec3())
}

/// All triangles of a geometry.
fn body_triangles(geometry: &BodyGeometry) -> Vec<Triangle> {
  geometry
    .indices
    .as_chunks::<3>()
    .0
    .iter()
    .map(|t| t.map(|i| dvec(geometry.vertices[i as usize].position)))
    .collect()
}

/// Points and normals of the vertices of a face, thinned out to `MAX_SAMPLES`.
fn face_samples(geometry: &BodyGeometry, index: u32) -> Vec<(DVec3, DVec3)> {
  let Some(range) = geometry.face_ranges.get(index as usize) else {
    return Vec::new();
  };
  let mut used: Vec<u32> = geometry.indices[range.start as usize..range.end as usize].to_vec();
  used.sort_unstable();
  used.dedup();
  let step = used.len().div_ceil(MAX_SAMPLES).max(1);
  used
    .iter()
    .step_by(step)
    .map(|i| {
      let vertex = &geometry.vertices[*i as usize];
      (dvec(vertex.position), dvec(vertex.normal))
    })
    .collect()
}

/// What a face lies on. The kernel's kind decides what is tried (a plane takes the normal, a cylinder is fitted, any other
/// surface has neither); a geometry without signatures falls back to what the tessellation shows.
fn face_surface(geometry: &BodyGeometry, index: u32, mark: &Mark) -> Surface {
  let cylinder = || {
    fit_cylinder(&face_samples(geometry, index))
      .map_or(Surface::Other, |(radius, axis)| Surface::Cylinder { radius, axis })
  };
  let plane = |normal: [f32; 3]| Surface::Plane { normal: dvec(normal) };
  match (mark.kind, mark.normal) {
    (Some(GeometryKind::Plane), Some(normal)) | (None, Some(normal)) => plane(normal),
    (Some(GeometryKind::Cylinder), _) | (None, None) => cylinder(),
    (Some(_), _) => Surface::Other,
  }
}

fn face_shape(geometry: &BodyGeometry, index: u32) -> Option<Shape3> {
  let mark = geometry.face_marks.get(index as usize)?;
  let triangles: Vec<Triangle> = geometry.face_triangles(index).map(triangle).collect();
  let surface = face_surface(geometry, index, mark);
  Some(Shape3::Face {
    triangles,
    surface,
    area: Some(f64::from(mark.size)),
  })
}

/// The corner points of an edge, in order.
fn edge_points(geometry: &BodyGeometry, index: u32) -> Vec<DVec3> {
  let segments = geometry.edge_segments(index);
  let mut points: Vec<DVec3> = segments.first().map(|first| dvec(first.a)).into_iter().collect();
  points.extend(segments.iter().map(|segment| dvec(segment.b)));
  points
}

/// Whether every point lies within a thousandth of the length on the line through the first and the last.
fn is_straight(points: &[DVec3]) -> bool {
  let (Some(first), Some(last)) = (points.first(), points.last()) else {
    return false;
  };
  let along = *last - *first;
  let length = along.length();
  if length < 1e-9 {
    return false;
  }
  let direction = along / length;
  points.iter().all(|p| {
    let offset = *p - *first;
    (offset - direction * offset.dot(direction)).length() < length * 1e-3
  })
}

/// What an edge is. The kernel's kind decides what is tried (a line takes its direction, a curve is fitted); a geometry
/// without signatures falls back to what the polyline shows.
fn edge_curve(points: &[DVec3], kind: Option<GeometryKind>) -> Curve {
  let line = || Curve::Line {
    direction: (points[points.len() - 1] - points[0]).normalize(),
  };
  let circle = || {
    fit_circle(points).map_or(Curve::Other, |(center, radius, normal)| Curve::Circle {
      center,
      radius,
      normal,
    })
  };
  match kind {
    Some(GeometryKind::Line) => line(),
    Some(_) => circle(),
    None if is_straight(points) => line(),
    None => circle(),
  }
}

fn edge_shape(geometry: &BodyGeometry, index: u32) -> Option<Shape3> {
  let points = edge_points(geometry, index);
  if points.len() < 2 {
    return None;
  }
  let mark = geometry.edge_marks.get(index as usize);
  Some(Shape3::Edge {
    curve: edge_curve(&points, mark.and_then(|mark| mark.kind)),
    length: mark.map(|mark| f64::from(mark.size)),
    points,
  })
}

fn body_shape(geometry: &BodyGeometry) -> Shape3 {
  Shape3::Body {
    min: geometry.bounds.min.as_dvec3(),
    max: geometry.bounds.max.as_dvec3(),
    triangles: body_triangles(geometry),
  }
}

/// The measurable form of a selected item of a body; `None` for a sketch element or profile (`sketch::sketch_thing`
/// makes those) or a stale index.
pub fn shape_of(item: &SelectionItem, geometry: &BodyGeometry) -> Option<Shape3> {
  match *item {
    SelectionItem::Body(_) => Some(body_shape(geometry)),
    SelectionItem::Face { index, .. } => face_shape(geometry, index),
    SelectionItem::Edge { index, .. } => edge_shape(geometry, index),
    SelectionItem::Vertex { index, .. } => geometry.points.get(index as usize).map(|p| Shape3::Point(dvec(*p))),
    SelectionItem::SketchElement { .. } | SelectionItem::Profile { .. } | SelectionItem::Sketch { .. } => None,
  }
}

/// The kernel's distance between two solid bodies (exact), or the bounding box gap when a mesh body is involved
/// (`Model::distance` decides which; the closest points come from the kernel for solids).
fn body_pair(model: &Model, a: BodyId, b: BodyId) -> Option<Distance> {
  let kernel = Kernel::lock();
  let found = model.distance(&kernel, a, b).ok()?;
  if !found.exact {
    let (first, second) = (model.bounds(&kernel, a).ok()?, model.bounds(&kernel, b).ok()?);
    let boxes = |bounds: daidalos_kernel::BoundingBox| (DVec3::from_array(bounds.min), DVec3::from_array(bounds.max));
    return super::shape::distance(
      &Shape3::Body {
        min: boxes(first).0,
        max: boxes(first).1,
        triangles: Vec::new(),
      },
      &Shape3::Body {
        min: boxes(second).0,
        max: boxes(second).1,
        triangles: Vec::new(),
      },
      &|| false,
    );
  }
  let (first, second) = (model.body(a)?, model.body(b)?);
  let points = kernel.distance(first, second).ok()?;
  Some(Distance {
    closest: Closest {
      distance: found.distance,
      a: DVec3::from_array(points.point_a),
      b: DVec3::from_array(points.point_b),
    },
    accuracy: Accuracy::Exact,
  })
}

/// The measurement of a selection (blocking: takes the kernel lock for two bodies, and compares meshes; call it off
/// the UI thread). `geometry_of` gives the tessellation a body has on screen; `cancelled` is asked while meshes are
/// compared, so a result nobody waits for any more is not finished.
pub fn measure_selection(
  items: &[SelectionItem],
  geometry_of: impl Fn(BodyId) -> Option<Arc<BodyGeometry>>,
  model: Option<&Model>,
  cancelled: &dyn Fn() -> bool,
) -> Measurement {
  let shapes: Vec<Shape3> = items
    .iter()
    .filter_map(|item| match item.body() {
      Some(body) => shape_of(item, geometry_of(body)?.as_ref()),
      None => sketch_thing(model?, item).map(|thing| thing.shape),
    })
    .collect();
  let exact = match (items, model) {
    ([SelectionItem::Body(a), SelectionItem::Body(b)], Some(model)) if a != b => body_pair(model, *a, *b),
    _ => None,
  };
  measure(&shapes, exact, cancelled)
}

#[cfg(test)]
mod tests {
  use std::sync::atomic::AtomicU64;
  use std::sync::{Arc, Mutex};

  use daidalos_kernel::MeshQuality;

  use super::*;
  use crate::viewport::demo::build_demo;
  use crate::viewport::job::{GeometryCache, body_geometry};

  struct Fixture {
    model: Arc<Model>,
    geometries: Vec<(BodyId, Arc<BodyGeometry>)>,
  }

  impl Fixture {
    fn new(demo: &str) -> Self {
      let model = build_demo(demo).unwrap();
      let cache = Mutex::new(GeometryCache::default());
      let revisions = AtomicU64::new(0);
      let geometries = model
        .document()
        .bodies()
        .iter()
        .map(|body| {
          let geometry = body_geometry(&model, body.id, MeshQuality::Normal, &cache, &revisions, 1).unwrap();
          (body.id, geometry)
        })
        .collect();
      Self { model, geometries }
    }

    fn geometry(&self, id: BodyId) -> Option<Arc<BodyGeometry>> {
      self
        .geometries
        .iter()
        .find(|(body, _)| *body == id)
        .map(|(_, g)| Arc::clone(g))
    }

    fn measure(&self, items: &[SelectionItem]) -> Measurement {
      measure_selection(items, |id| self.geometry(id), Some(&self.model), &|| false)
    }
  }

  const FIRST: BodyId = BodyId(1);
  const SECOND: BodyId = BodyId(2);

  fn face_where(geometry: &BodyGeometry, wanted: impl Fn(&Shape3) -> bool) -> Vec<u32> {
    (0..geometry.face_ranges.len() as u32)
      .filter(|index| face_shape(geometry, *index).is_some_and(|shape| wanted(&shape)))
      .collect()
  }

  fn value<'a>(measurement: &'a Measurement, label: &str) -> &'a str {
    measurement
      .lines
      .iter()
      .find(|line| line.label == label)
      .map_or("", |line| line.value.as_str())
  }

  #[test]
  fn the_faces_of_the_block_are_flat_with_the_analytic_area_and_spacing() {
    let fixture = Fixture::new("block");
    let geometry = fixture.geometry(FIRST).unwrap();
    let up =
      |shape: &Shape3| matches!(shape, Shape3::Face { surface: Surface::Plane { normal }, .. } if normal.z > 0.99);
    let down =
      |shape: &Shape3| matches!(shape, Shape3::Face { surface: Surface::Plane { normal }, .. } if normal.z < -0.99);
    let (top, bottom) = (face_where(&geometry, up), face_where(&geometry, down));
    assert_eq!((top.len(), bottom.len()), (1, 1));
    let item = |index| SelectionItem::Face { body: FIRST, index };
    let area = fixture.measure(&[item(top[0])]);
    assert_eq!(value(&area, "Area"), "800 mm\u{b2}");
    let pair = fixture.measure(&[item(top[0]), item(bottom[0])]);
    assert_eq!(value(&pair, "Distance"), "5 mm");
    assert_eq!(value(&pair, "Angle"), "0\u{b0}");
    assert_eq!(value(&pair, "Angle of the normals"), "180\u{b0}");
    assert_eq!(value(&pair, "\u{394}Z"), "5 mm");
  }

  #[test]
  fn the_bores_and_rounded_corners_of_the_bracket_have_their_radius() {
    let fixture = Fixture::new("bracket");
    let plate = fixture.geometry(FIRST).unwrap();
    let radius = |shape: &Shape3| shape.radius().map(|r| (r * 100.0).round() / 100.0);
    let cylinders = face_where(&plate, |shape| radius(shape).is_some());
    let radii: Vec<f64> = cylinders
      .iter()
      .filter_map(|index| face_shape(&plate, *index).and_then(|shape| radius(&shape)))
      .collect();
    assert_eq!(
      radii.iter().filter(|r| **r == 3.5).count(),
      2,
      "two bores of 7 mm: {radii:?}"
    );
    assert_eq!(
      radii.iter().filter(|r| **r == 4.0).count(),
      4,
      "four corners of 4 mm: {radii:?}"
    );
    let bore = cylinders
      .iter()
      .find(|index| face_shape(&plate, **index).and_then(|s| radius(&s)) == Some(3.5))
      .unwrap();
    let result = fixture.measure(&[SelectionItem::Face {
      body: FIRST,
      index: *bore,
    }]);
    assert_eq!(
      (value(&result, "Radius"), value(&result, "Diameter")),
      ("3.5 mm", "7 mm")
    );
  }

  #[test]
  fn a_circular_edge_of_a_bore_has_its_radius() {
    let fixture = Fixture::new("bracket");
    let plate = fixture.geometry(FIRST).unwrap();
    let circles: Vec<u32> = (0..plate.edge_ranges.len() as u32)
      .filter(|index| matches!(edge_shape(&plate, *index), Some(Shape3::Edge { curve: Curve::Circle { radius, .. }, .. }) if (radius - 3.5).abs() < 1e-3))
      .collect();
    assert!(
      circles.len() >= 2,
      "each bore has a ring at the top and one at the bottom"
    );
    let result = fixture.measure(&[SelectionItem::Edge {
      body: FIRST,
      index: circles[0],
    }]);
    assert_eq!(value(&result, "Radius"), "3.5 mm");
    assert!(
      value(&result, "Length").starts_with("21.99"),
      "2 pi r: {}",
      value(&result, "Length")
    );
  }

  #[test]
  fn two_solid_bodies_are_measured_by_the_kernel_and_one_body_by_its_box() {
    let fixture = Fixture::new("bracket");
    let both = fixture.measure(&[SelectionItem::Body(FIRST), SelectionItem::Body(SECOND)]);
    assert_eq!(
      value(&both, "Distance"),
      "10 mm",
      "plate ends at x = 40, the block starts at 50"
    );
    assert_eq!(value(&both, "\u{394}X"), "10 mm");
    assert_eq!(value(&both, "Bounding box"), "104 \u{d7} 40 \u{d7} 20 mm");
    let one = fixture.measure(&[SelectionItem::Body(FIRST)]);
    assert_eq!(value(&one, "Bounding box"), "80 \u{d7} 40 \u{d7} 6 mm");
  }

  #[test]
  fn a_vertex_and_a_face_and_missing_geometry() {
    let fixture = Fixture::new("block");
    let geometry = fixture.geometry(FIRST).unwrap();
    let corner = geometry
      .points
      .iter()
      .position(|p| p[0] > 19.0 && p[1] > 9.0 && p[2] > 4.0)
      .unwrap() as u32;
    let result = fixture.measure(&[SelectionItem::Vertex {
      body: FIRST,
      index: corner,
    }]);
    assert_eq!(value(&result, "Position"), "(20, 10, 5) mm");
    assert!(
      fixture
        .measure(&[SelectionItem::Vertex {
          body: BodyId(9),
          index: 0
        }])
        .is_empty()
    );
    assert!(
      fixture
        .measure(&[
          SelectionItem::SketchElement { sketch: 99, element: 1 },
          SelectionItem::Profile { sketch: 99, profile: 1 }
        ])
        .is_empty(),
      "a sketch that is not there measures nothing"
    );
    assert!(
      shape_of(
        &SelectionItem::Face {
          body: FIRST,
          index: 999
        },
        &geometry
      )
      .is_none()
    );
  }
}
