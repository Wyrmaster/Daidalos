//! Picking without GL: the encoding of picking ids, reading a window of an id image, the rules that turn what was found
//! under the pointer into a selection item, and a CPU picker (ray casting and screen space distances) that the tests and
//! the smoke test use as the reference for the GL id pass, and that the viewport falls back to without GL.
//!
//! # Id encoding
//!
//! The id pass draws every face, edge segment and vertex in one RGBA8 colour, the 32 bit id with its least significant
//! byte in red and the most significant one in alpha:
//!
//! ```text
//! bits 31..30  kind   0 nothing (the cleared background), 1 face, 2 edge, 3 vertex
//! bits 29..20  slot   the position of the body in the list of visible bodies of that frame (0..1023)
//! bits 19..0   index  face or edge index of the kernel, or vertex index (`BodyGeometry::points`); 0xFFFFF = none
//! ```
//!
//! Limits and how they degrade: at most `MAX_BODIES` = 1024 visible bodies can be picked (the others are drawn but get
//! no id pass); a body can have `NO_INDEX` = 1 048 575 faces, edges or vertices that can be picked, items above that
//! and imported-mesh edges carry the index `NO_INDEX` and are ignored when reading the image (they still hide what is
//! behind them). The image is not multisampled and not blended, so ids are never mixed.

use daidalos_model::document::{BodyId, OriginPlane};
use glam::Vec2;
use glam::Vec3;

use super::camera::{Camera, Ray};
use super::geometry::{BodyGeometry, BodyKind, INDEX_BITS, NO_INDEX};
use super::scene::{Scene, SceneBody};
use super::selection::{PickFilter, SelectionItem};

/// Bits of the body slot and of the kind in an id.
pub const SLOT_BITS: u32 = 10;
pub const KIND_SHIFT: u32 = INDEX_BITS + SLOT_BITS;
/// Number of bodies that can be told apart in one id image.
pub const MAX_BODIES: usize = 1 << SLOT_BITS;

/// Half size in logical pixels of the area around the pointer that is searched for edges and vertices.
pub const PICK_RADIUS: f32 = 3.0;
/// Width of an edge and size of a vertex in the id image, in logical pixels (wider than they are drawn).
pub const PICK_EDGE_WIDTH: f32 = 4.0;
pub const PICK_VERTEX_SIZE: f32 = 8.0;

/// What an id names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
  Face = 1,
  Edge = 2,
  Vertex = 3,
}

/// The id of item `index` of `slot` (the id with index 0 is what the shaders OR the item index into).
pub fn encode(kind: HitKind, slot: usize, index: u32) -> u32 {
  ((kind as u32) << KIND_SHIFT) | ((slot as u32 & (MAX_BODIES as u32 - 1)) << INDEX_BITS) | (index & NO_INDEX)
}

/// Kind, slot and index of an id; `None` for the background and for items without an index.
pub fn decode(id: u32) -> Option<(HitKind, usize, u32)> {
  let kind = match id >> KIND_SHIFT {
    1 => HitKind::Face,
    2 => HitKind::Edge,
    3 => HitKind::Vertex,
    _ => return None,
  };
  let index = id & NO_INDEX;
  (index != NO_INDEX).then_some((kind, ((id >> INDEX_BITS) as usize) & (MAX_BODIES - 1), index))
}

/// The id of one pixel as read back (red is the least significant byte).
pub fn id_of_pixel(pixel: [u8; 4]) -> u32 {
  u32::from_le_bytes(pixel)
}

/// An item under or near the pointer; `distance` is in logical pixels from the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
  pub body: BodyId,
  pub index: u32,
  pub distance: f32,
}

/// The best vertex, edge and face found at a pointer position (each kind separately, the rules choose between them).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Candidates {
  pub vertex: Option<Hit>,
  pub edge: Option<Hit>,
  pub face: Option<Hit>,
}

impl Candidates {
  /// Body and index of the vertex, edge and face (for comparing two pickers: the distances differ in the last digits).
  pub fn ids(&self) -> [Option<(BodyId, u32)>; 3] {
    [self.vertex, self.edge, self.face].map(|hit| hit.map(|hit| (hit.body, hit.index)))
  }

  pub fn is_empty(&self) -> bool {
    self.vertex.is_none() && self.edge.is_none() && self.face.is_none()
  }

  fn slot(&mut self, kind: HitKind) -> &mut Option<Hit> {
    match kind {
      HitKind::Face => &mut self.face,
      HitKind::Edge => &mut self.edge,
      HitKind::Vertex => &mut self.vertex,
    }
  }

  fn has(&mut self, kind: HitKind) -> bool {
    self.slot(kind).is_some()
  }

  /// Keeps `hit` when it is nearer than the one found so far.
  fn offer(&mut self, kind: HitKind, hit: Hit) {
    let slot = self.slot(kind);
    if slot.is_none_or(|best| hit.distance < best.distance) {
      *slot = Some(hit);
    }
  }
}

/// A rectangle of the id image in device pixels, origin at the bottom left like GL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
  pub x: i32,
  pub y: i32,
  pub width: i32,
  pub height: i32,
}

/// The window of `radius` device pixels around the device pixel containing `at` (x to the right, y up), cut to the
/// image; `None` when `at` is outside of it.
pub fn window_around(at: Vec2, radius: i32, size: (i32, i32)) -> Option<Window> {
  let (cx, cy) = (at.x.floor() as i32, at.y.floor() as i32);
  if cx < 0 || cy < 0 || cx >= size.0 || cy >= size.1 {
    return None;
  }
  let (x0, y0) = ((cx - radius).max(0), (cy - radius).max(0));
  let (x1, y1) = ((cx + radius + 1).min(size.0), (cy + radius + 1).min(size.1));
  Some(Window {
    x: x0,
    y: y0,
    width: x1 - x0,
    height: y1 - y0,
  })
}

/// The face in the pixel under the pointer, read right after the faces were drawn (the wider edges and vertices drawn
/// afterwards would cover it).
pub fn face_hit(pixel: [u8; 4], bodies: &[BodyId]) -> Option<Hit> {
  let (kind, slot, index) = decode(id_of_pixel(pixel))?;
  let body = bodies.get(slot).copied()?;
  (kind == HitKind::Face).then_some(Hit {
    body,
    index,
    distance: 0.0,
  })
}

/// The nearest item of kind `wanted` (an edge or a vertex) in the RGBA pixels of a window (rows from the bottom), read
/// after that kind was drawn and before the next one covered it. `at` is the pointer in device pixels (y up), `bodies`
/// maps slots to bodies, `scale` converts device to logical pixels.
pub fn decode_window(
  pixels: &[u8],
  window: &Window,
  at: Vec2,
  bodies: &[BodyId],
  (wanted, scale): (HitKind, f32),
) -> Option<Hit> {
  let mut best: Option<Hit> = None;
  for (n, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
    let Some((_, slot, index)) = decode(id_of_pixel(*pixel)).filter(|(kind, ..)| *kind == wanted) else {
      continue;
    };
    let Some(body) = bodies.get(slot).copied() else {
      continue;
    };
    let (x, y) = (window.x + n as i32 % window.width, window.y + n as i32 / window.width);
    let distance = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(at) / scale;
    if best.is_none_or(|current| distance < current.distance) {
      best = Some(Hit { body, index, distance });
    }
  }
  best
}

// ----- rules -----

/// The selection item for a hit of `kind`; a face of an imported mesh is the body (a mesh has no topology).
fn item_of(kind: HitKind, hit: Hit, scene: &Scene) -> SelectionItem {
  let mesh = scene
    .geometry(hit.body)
    .is_some_and(|geometry| geometry.kind == BodyKind::Mesh);
  match kind {
    HitKind::Face if mesh => SelectionItem::Body(hit.body),
    HitKind::Face => SelectionItem::Face {
      body: hit.body,
      index: hit.index,
    },
    HitKind::Edge => SelectionItem::Edge {
      body: hit.body,
      index: hit.index,
    },
    HitKind::Vertex => SelectionItem::Vertex {
      body: hit.body,
      index: hit.index,
    },
  }
}

/// The body of the best hit: face, then edge, then vertex.
fn body_of(candidates: &Candidates) -> Option<BodyId> {
  [candidates.face, candidates.edge, candidates.vertex]
    .into_iter()
    .flatten()
    .map(|hit| hit.body)
    .next()
}

/// The kinds a filter takes, best first.
fn kinds_for(filter: PickFilter) -> &'static [HitKind] {
  match filter {
    PickFilter::Smart => &[HitKind::Vertex, HitKind::Edge, HitKind::Face],
    PickFilter::Faces => &[HitKind::Face],
    PickFilter::Edges => &[HitKind::Edge],
    PickFilter::Vertices => &[HitKind::Vertex],
    PickFilter::Bodies | PickFilter::Profiles => &[],
  }
}

impl Candidates {
  fn of_kind(&self, kind: HitKind) -> Option<Hit> {
    match kind {
      HitKind::Face => self.face,
      HitKind::Edge => self.edge,
      HitKind::Vertex => self.vertex,
    }
  }
}

/// What a click or a hover picks from `candidates`. `whole_body` (Alt or a double click) and the `Bodies` filter pick
/// the body of any hit. Smart takes a vertex over an edge over a face (vertices and edges were found within a few
/// pixels of the pointer, the face under it); the other filters take their own kind only.
pub fn resolve(filter: PickFilter, whole_body: bool, candidates: &Candidates, scene: &Scene) -> Option<SelectionItem> {
  if whole_body || filter == PickFilter::Bodies {
    return body_of(candidates).map(SelectionItem::Body);
  }
  kinds_for(filter)
    .iter()
    .find_map(|&kind| candidates.of_kind(kind).map(|hit| item_of(kind, hit, scene)))
}

// ----- CPU picker -----

/// What the CPU picker needs to know about the frame besides the scene and the camera.
#[derive(Clone, Copy, Debug)]
pub struct CpuPick {
  /// The pointer in logical pixels (origin top left).
  pub at: Vec2,
  /// Wireframe: faces are not pickable and hide nothing.
  pub wireframe: bool,
}

/// Tolerances of the CPU picker in logical pixels: what the GL window finds (the window radius plus half the width of an
/// edge or the size of a vertex).
pub const EDGE_TOLERANCE: f32 = PICK_RADIUS + PICK_EDGE_WIDTH * 0.5;
pub const VERTEX_TOLERANCE: f32 = PICK_RADIUS + PICK_VERTEX_SIZE * 0.5;

/// Distance of a point behind the nearest face that still counts as visible, as a share of the scene radius.
const DEPTH_SLACK: f32 = 5e-4;

/// Moller-Trumbore ray / triangle intersection (both sides); the distance along the ray.
fn ray_triangle(ray: &Ray, [a, b, c]: [Vec3; 3]) -> Option<f32> {
  let (edge1, edge2) = (b - a, c - a);
  let p = ray.direction.cross(edge2);
  let determinant = edge1.dot(p);
  if determinant.abs() < 1e-12 {
    return None;
  }
  let inverse = 1.0 / determinant;
  let offset = ray.origin - a;
  let u = offset.dot(p) * inverse;
  let q = offset.cross(edge1);
  let v = ray.direction.dot(q) * inverse;
  let t = edge2.dot(q) * inverse;
  (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

/// The nearest face a ray hits in one body: its face index (0 for a mesh body) and the distance.
fn nearest_in_body(body: &SceneBody, ray: &Ray) -> Option<(u32, f32)> {
  let inverse = body.transform.inverse();
  let local = Ray {
    origin: inverse.transform_point3(ray.origin),
    direction: inverse.transform_vector3(ray.direction),
  };
  let geometry: &BodyGeometry = &body.geometry;
  let triangles = |range: std::ops::Range<usize>| {
    geometry.indices[range].as_chunks::<3>().0.iter().filter_map(|t| {
      ray_triangle(
        &local,
        t.map(|i| Vec3::from_array(geometry.vertices[i as usize].position)),
      )
    })
  };
  if geometry.kind == BodyKind::Mesh {
    return triangles(0..geometry.indices.len())
      .min_by(f32::total_cmp)
      .map(|t| (0, t));
  }
  geometry
    .face_ranges
    .iter()
    .enumerate()
    .filter_map(|(face, range)| {
      triangles(range.start as usize..range.end as usize)
        .min_by(f32::total_cmp)
        .map(|t| (face as u32, t))
    })
    .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The nearest face in the scene along a ray: body, face index and distance.
pub fn nearest_face(scene: &Scene, ray: &Ray) -> Option<(BodyId, u32, f32)> {
  scene
    .bodies()
    .filter(|body| body.visible)
    .filter_map(|body| nearest_in_body(body, ray).map(|(face, t)| (body.id, face, t)))
    .min_by(|a, b| a.2.total_cmp(&b.2))
}

/// How far along the ray of the pointer the nearest part of a body is, as the id pass sees it: the face under the pointer,
/// and the edges and corners within the pick tolerance that no face hides (they are picked as the body too, so a click
/// beside a silhouette is the body's). `None` when no body is there. FR-27 compares this with the origin quads and axes.
pub fn nearest_body_depth(scene: &Scene, camera: &Camera, request: CpuPick) -> Option<f32> {
  let ray = camera.ray(request.at);
  let face = (!request.wireframe)
    .then(|| nearest_face(scene, &ray))
    .flatten()
    .map(|(_, _, depth)| depth);
  let picker = CpuPicker {
    scene,
    camera,
    request,
    slack: scene.extent().radius() * DEPTH_SLACK,
  };
  let project = camera.projector(Some(&scene.extent()));
  let mut near = Vec::new();
  for body in scene
    .bodies()
    .filter(|body| body.visible && body.geometry.kind == BodyKind::Solid)
  {
    picker.near_edges(body, &project, &mut near);
    picker.near_vertices(body, &project, &mut near);
  }
  near
    .iter()
    .filter(|item| !picker.hidden(item.point))
    .map(|item| (item.point - ray.origin).dot(ray.direction))
    .chain(face)
    .min_by(f32::total_cmp)
}

/// Screen space distance of `point` to the segment `a`-`b` and the parameter of the closest point on it.
pub(super) fn segment_distance(point: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
  let along = b - a;
  let length_squared = along.length_squared();
  let t = if length_squared > 1e-12 {
    ((point - a).dot(along) / length_squared).clamp(0.0, 1.0)
  } else {
    0.0
  };
  (point.distance(a + along * t), t)
}

/// A point of an edge or a vertex that is near the pointer on the screen, waiting for the visibility test.
struct Near {
  kind: HitKind,
  body: BodyId,
  index: u32,
  distance: f32,
  point: Vec3,
}

struct CpuPicker<'a> {
  scene: &'a Scene,
  camera: &'a Camera,
  request: CpuPick,
  slack: f32,
}

impl CpuPicker<'_> {
  /// Whether a face is in front of `point` along the ray through its own pixel (nothing hides in wireframe).
  fn hidden(&self, point: Vec3) -> bool {
    if self.request.wireframe {
      return false;
    }
    let extent = self.scene.extent();
    let Some(pixel) = self.camera.project(point, Some(&extent)) else {
      return true;
    };
    covered_at(self.scene, self.camera, pixel, point, self.slack)
  }

  fn near_edges(&self, body: &SceneBody, project: &dyn Fn(Vec3) -> Option<Vec2>, out: &mut Vec<Near>) {
    for (edge, range) in body.geometry.edge_ranges.iter().enumerate() {
      for segment in &body.geometry.segments[range.start as usize..range.end as usize] {
        let world = |p: [f32; 3]| body.transform.transform_point3(Vec3::from_array(p));
        let (a, b) = (world(segment.a), world(segment.b));
        let (Some(pa), Some(pb)) = (project(a), project(b)) else {
          continue;
        };
        let (distance, t) = segment_distance(self.request.at, pa, pb);
        if distance <= EDGE_TOLERANCE {
          out.push(Near {
            kind: HitKind::Edge,
            body: body.id,
            index: super::geometry::pick_index(edge),
            distance,
            point: a.lerp(b, t),
          });
        }
      }
    }
  }

  fn near_vertices(&self, body: &SceneBody, project: &dyn Fn(Vec3) -> Option<Vec2>, out: &mut Vec<Near>) {
    for (index, point) in body.geometry.points.iter().enumerate() {
      let world = body.transform.transform_point3(Vec3::from_array(*point));
      let Some(pixel) = project(world) else {
        continue;
      };
      let distance = pixel.distance(self.request.at);
      if distance <= VERTEX_TOLERANCE {
        out.push(Near {
          kind: HitKind::Vertex,
          body: body.id,
          index: super::geometry::pick_index(index),
          distance,
          point: world,
        });
      }
    }
  }

  fn faces(&self, candidates: &mut Candidates) {
    if self.request.wireframe {
      return;
    }
    let ray = self.camera.ray(self.request.at);
    if let Some((body, index, _)) = nearest_face(self.scene, &ray) {
      candidates.face = Some(Hit {
        body,
        index,
        distance: 0.0,
      });
    }
  }
}

/// Whether a face is in front of `point` along the ray through `pixel`.
fn covered_at(scene: &Scene, camera: &Camera, pixel: Vec2, point: Vec3, slack: f32) -> bool {
  let ray = camera.ray(pixel);
  let depth = (point - ray.origin).dot(ray.direction);
  nearest_face(scene, &ray).is_some_and(|(_, _, t)| t < depth - slack)
}

/// Whether `point` is seen at its own pixel or at a pixel within `radius` pixels of it (eight directions): where a
/// vertex marker of that size pokes out beside an occluder.
pub fn exposed_within(scene: &Scene, camera: &Camera, point: Vec3, radius: f32) -> bool {
  let slack = scene.extent().radius() * DEPTH_SLACK;
  let extent = scene.extent();
  let Some(centre) = camera.project(point, Some(&extent)) else {
    return false;
  };
  let steps = (0..8).map(|i| {
    let angle = i as f32 * std::f32::consts::FRAC_PI_4;
    Vec2::new(angle.cos(), angle.sin()) * radius
  });
  std::iter::once(Vec2::ZERO)
    .chain(steps)
    .any(|offset| !covered_at(scene, camera, centre + offset, point, slack))
}

/// The reference picker: what the id pass finds at `request.at`, computed from the scene geometry on the CPU. Edges and
/// vertices count when their screen distance is within the tolerances above and no face is in front of them.
pub fn pick_cpu(scene: &Scene, camera: &Camera, request: CpuPick) -> Candidates {
  let slack = scene.extent().radius() * DEPTH_SLACK;
  let picker = CpuPicker {
    scene,
    camera,
    request,
    slack,
  };
  let mut candidates = Candidates::default();
  picker.faces(&mut candidates);
  let extent = scene.extent();
  let project = camera.projector(Some(&extent));
  let mut near = Vec::new();
  for body in scene
    .bodies()
    .filter(|body| body.visible && body.geometry.kind == BodyKind::Solid)
  {
    picker.near_edges(body, &project, &mut near);
    picker.near_vertices(body, &project, &mut near);
  }
  near.sort_by(|a, b| a.distance.total_cmp(&b.distance));
  for item in near {
    if candidates.has(item.kind) || picker.hidden(item.point) {
      continue;
    }
    candidates.offer(
      item.kind,
      Hit {
        body: item.body,
        index: item.index,
        distance: item.distance,
      },
    );
  }
  candidates
}

/// The origin plane quad a ray goes through, the nearest one in front of the eye: the quads are squares of side
/// `2 * half` around the origin (FR-18, the picker for a new sketch's plane).
pub fn origin_plane_at(ray: &Ray, half: f32) -> Option<OriginPlane> {
  origin_plane_hit(ray, half).map(|(plane, _)| plane)
}

/// The origin plane quad a ray goes through and how far along the ray it is (FR-27 compares that with the bodies).
pub fn origin_plane_hit(ray: &Ray, half: f32) -> Option<(OriginPlane, f32)> {
  let planes = [
    (OriginPlane::Xy, Vec3::X, Vec3::Y),
    (OriginPlane::Xz, Vec3::X, Vec3::Z),
    (OriginPlane::Yz, Vec3::Y, Vec3::Z),
  ];
  planes
    .into_iter()
    .filter_map(|(plane, u, v)| {
      let normal = u.cross(v);
      let denominator = ray.direction.dot(normal);
      if denominator.abs() < 1e-6 {
        return None;
      }
      let t = -ray.origin.dot(normal) / denominator;
      let at = ray.origin + ray.direction * t;
      (t > 0.0 && at.dot(u).abs() <= half && at.dot(v).abs() <= half).then_some((plane, t))
    })
    .min_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
  use std::sync::Arc;

  use super::*;
  use crate::viewport::bounds::Aabb;
  use crate::viewport::geometry::Vertex;
  use crate::viewport::scene::SceneUpdate;

  fn ray(origin: [f32; 3], direction: [f32; 3]) -> Ray {
    Ray {
      origin: Vec3::from(origin),
      direction: Vec3::from(direction).normalize(),
    }
  }

  #[test]
  fn a_ray_from_above_hits_the_xy_quad_and_one_from_the_front_the_xz_quad() {
    assert_eq!(
      origin_plane_at(&ray([10.0, 12.0, 100.0], [0.0, 0.0, -1.0]), 50.0),
      Some(OriginPlane::Xy)
    );
    assert_eq!(
      origin_plane_at(&ray([10.0, -100.0, 12.0], [0.0, 1.0, 0.0]), 50.0),
      Some(OriginPlane::Xz)
    );
    assert_eq!(
      origin_plane_at(&ray([100.0, 10.0, 12.0], [-1.0, 0.0, 0.0]), 50.0),
      Some(OriginPlane::Yz)
    );
  }

  #[test]
  fn a_ray_outside_the_quads_behind_the_eye_or_along_a_plane_hits_nothing() {
    assert_eq!(origin_plane_at(&ray([60.0, 0.0, 100.0], [0.0, 0.0, -1.0]), 50.0), None);
    assert_eq!(origin_plane_at(&ray([10.0, 12.0, 100.0], [0.0, 0.0, 1.0]), 50.0), None);
    assert_eq!(origin_plane_at(&ray([60.0, 70.0, 0.0], [-1.0, 0.0, 0.0]), 50.0), None);
  }

  #[test]
  fn the_nearest_quad_wins() {
    // From above and the side, the ray goes through the XY quad (z = 0) and the XZ quad (y = 0): which one first?
    let from = ray([10.0, 30.0, 40.0], [0.0, -1.0, -1.0]);
    assert_eq!(origin_plane_at(&from, 50.0), Some(OriginPlane::Xz));
    let from = ray([10.0, 40.0, 30.0], [0.0, -1.0, -1.0]);
    assert_eq!(origin_plane_at(&from, 50.0), Some(OriginPlane::Xy));
  }

  #[test]
  fn ids_round_trip_and_the_background_is_nothing() {
    for (kind, slot, index) in [
      (HitKind::Face, 0, 0),
      (HitKind::Edge, 5, 1234),
      (HitKind::Vertex, MAX_BODIES - 1, NO_INDEX - 1),
    ] {
      assert_eq!(decode(encode(kind, slot, index)), Some((kind, slot, index)));
    }
    assert_eq!(decode(0), None, "kind 0 is the cleared background");
    assert_eq!(decode(encode(HitKind::Face, 3, NO_INDEX)), None, "no item index");
    assert_eq!(
      decode(encode(HitKind::Face, 0, 0)).map(|d| d.2),
      Some(0),
      "face 0 of slot 0 is not the background"
    );
  }

  #[test]
  fn the_least_significant_byte_is_red_and_the_kind_is_in_alpha() {
    let id = encode(HitKind::Edge, 2, 0x0A0B0);
    let [r, g, b, a] = id.to_le_bytes();
    assert_eq!(r, 0xB0);
    assert_eq!(g, 0xA0);
    assert_eq!(
      b & 0x0F,
      0,
      "slot bits start at bit 20, above the low nibble of the blue byte"
    );
    assert_eq!(a >> 6, 2, "the kind is the top two bits");
    assert_eq!(id_of_pixel([r, g, b, a]), id);
  }

  #[test]
  fn an_oversize_slot_or_index_cannot_leak_into_other_fields() {
    assert_eq!(decode(encode(HitKind::Face, MAX_BODIES + 3, u32::MAX)), None);
    let id = encode(HitKind::Vertex, MAX_BODIES + 3, 7);
    assert_eq!(decode(id), Some((HitKind::Vertex, 3, 7)));
  }

  #[test]
  fn windows_are_cut_to_the_image() {
    assert_eq!(
      window_around(Vec2::new(50.5, 20.2), 4, (100, 100)),
      Some(Window {
        x: 46,
        y: 16,
        width: 9,
        height: 9
      })
    );
    assert_eq!(
      window_around(Vec2::new(1.0, 98.9), 4, (100, 100)),
      Some(Window {
        x: 0,
        y: 94,
        width: 6,
        height: 6
      })
    );
    assert_eq!(window_around(Vec2::new(-0.1, 5.0), 4, (100, 100)), None);
    assert_eq!(window_around(Vec2::new(5.0, 100.0), 4, (100, 100)), None);
  }

  fn pixels(window: &Window, set: &[((i32, i32), u32)]) -> Vec<u8> {
    let mut bytes = vec![0_u8; (window.width * window.height * 4) as usize];
    for &((x, y), id) in set {
      let at = ((y - window.y) * window.width + (x - window.x)) as usize * 4;
      bytes[at..at + 4].copy_from_slice(&id.to_le_bytes());
    }
    bytes
  }

  #[test]
  fn the_window_gives_the_nearest_edge_and_vertex_and_the_face_pixel_is_read_apart() {
    let window = Window {
      x: 10,
      y: 10,
      width: 9,
      height: 9,
    };
    let at = Vec2::new(14.5, 14.5);
    let bodies = [BodyId(7), BodyId(8)];
    let set = [
      ((14, 14), encode(HitKind::Face, 1, 3)),
      ((16, 14), encode(HitKind::Edge, 0, 9)),
      ((11, 14), encode(HitKind::Edge, 1, 2)),
      ((14, 17), encode(HitKind::Vertex, 0, 4)),
    ];
    let read = |kind, scale| decode_window(&pixels(&window, &set), &window, at, &bodies, (kind, scale));
    let (vertex, edge) = (read(HitKind::Vertex, 1.0).unwrap(), read(HitKind::Edge, 1.0).unwrap());
    assert_eq!((vertex.body, vertex.index), (BodyId(7), 4));
    assert_eq!(
      (edge.body, edge.index),
      (BodyId(7), 9),
      "the edge two pixels away beats the one three pixels away"
    );
    assert!((edge.distance - 2.0).abs() < 1e-6);
    assert!(
      (read(HitKind::Edge, 2.0).unwrap().distance - 1.0).abs() < 1e-6,
      "distances are logical pixels"
    );
    let face = face_hit(encode(HitKind::Face, 1, 3).to_le_bytes(), &bodies).unwrap();
    assert_eq!((face.body, face.index), (BodyId(8), 3));
    assert!(face_hit(encode(HitKind::Edge, 1, 3).to_le_bytes(), &bodies).is_none());
    assert!(face_hit([0; 4], &bodies).is_none());
    assert!(face_hit(encode(HitKind::Face, 5, 3).to_le_bytes(), &bodies).is_none());
  }

  #[test]
  fn unknown_slots_and_items_without_an_index_are_ignored() {
    let window = Window {
      x: 0,
      y: 0,
      width: 3,
      height: 3,
    };
    let set = [
      ((1, 1), encode(HitKind::Face, 5, 0)),
      ((0, 1), encode(HitKind::Edge, 0, NO_INDEX)),
    ];
    let read = |kind| {
      decode_window(
        &pixels(&window, &set),
        &window,
        Vec2::new(1.5, 1.5),
        &[BodyId(1)],
        (kind, 1.0),
      )
    };
    assert!(read(HitKind::Face).is_none() && read(HitKind::Edge).is_none());
  }

  /// A unit cube body from (0,0,0) to (10,10,10) with its 6 faces, 12 edges and 8 corners.
  fn cube_geometry(revision: u64, kind: BodyKind) -> BodyGeometry {
    let p = |x: f32, y: f32, z: f32| [x * 10.0, y * 10.0, z * 10.0];
    // Faces: -z, +z, -y, +y, -x, +x as quads; every face has its own vertices.
    let quads: [[[f32; 3]; 4]; 6] = [
      [p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)],
      [p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)],
      [p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)],
      [p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.), p(1., 1., 0.)],
      [p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.), p(0., 1., 0.)],
      [p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)],
    ];
    let mut geometry = BodyGeometry::blank(revision, kind);
    for quad in &quads {
      let base = geometry.vertices.len() as u32;
      geometry.vertices.extend(quad.iter().map(|&position| Vertex {
        position,
        normal: [0.0, 0.0, 1.0],
      }));
      let start = geometry.indices.len() as u32;
      geometry
        .indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
      geometry.face_ranges.push(start..start + 6);
      geometry.face_marks.push(Default::default());
    }
    let polylines: Vec<Vec<[f32; 3]>> = vec![
      vec![p(0., 0., 0.), p(1., 0., 0.)],
      vec![p(1., 0., 0.), p(1., 1., 0.)],
      vec![p(1., 1., 0.), p(0., 1., 0.)],
      vec![p(0., 1., 0.), p(0., 0., 0.)],
      vec![p(0., 0., 1.), p(1., 0., 1.)],
      vec![p(1., 0., 1.), p(1., 1., 1.)],
      vec![p(1., 1., 1.), p(0., 1., 1.)],
      vec![p(0., 1., 1.), p(0., 0., 1.)],
      vec![p(0., 0., 0.), p(0., 0., 1.)],
      vec![p(1., 0., 0.), p(1., 0., 1.)],
      vec![p(1., 1., 0.), p(1., 1., 1.)],
      vec![p(0., 1., 0.), p(0., 1., 1.)],
    ];
    let (segments, ranges) = crate::viewport::geometry::polyline_segments(&polylines);
    geometry.segments = segments;
    geometry.edge_ranges = ranges;
    geometry.points = [0., 1.]
      .iter()
      .flat_map(|&x| {
        [0., 1.]
          .iter()
          .flat_map(move |&y| [0., 1.].iter().map(move |&z| p(x, y, z)))
      })
      .collect();
    geometry.bounds = Aabb::from_points([p(0., 0., 0.), p(1., 1., 1.)]);
    geometry
  }

  fn scene_with(id: u64, geometry: BodyGeometry) -> Scene {
    let mut scene = Scene::new();
    scene.apply(SceneUpdate::Layout {
      generation: 1,
      bodies: vec![(BodyId(id), true)],
    });
    scene.apply(SceneUpdate::Body {
      generation: 1,
      id: BodyId(id),
      geometry: Arc::new(geometry),
    });
    scene
  }

  fn camera() -> Camera {
    let mut camera = Camera::default();
    camera.set_size(800.0, 600.0);
    let bounds = Aabb::from_points([[0.0; 3], [10.0; 3]]);
    let pose = camera.fit_pose(&bounds);
    camera.jump_to(pose);
    camera
  }

  fn at(point: Vec3, scene: &Scene, camera: &Camera) -> Vec2 {
    camera.project(point, Some(&scene.extent())).unwrap()
  }

  fn pick(scene: &Scene, camera: &Camera, point: Vec2, wireframe: bool) -> Candidates {
    pick_cpu(scene, camera, CpuPick { at: point, wireframe })
  }

  #[test]
  fn the_cpu_picker_finds_the_front_face_the_nearest_edge_and_a_corner() {
    let scene = scene_with(1, cube_geometry(1, BodyKind::Solid));
    let camera = camera();
    // The default view looks from +x, -y, +z (isometric): the +z, -y and +x faces are visible.
    let top_centre = at(Vec3::new(5.0, 5.0, 10.0), &scene, &camera);
    let found = pick(&scene, &camera, top_centre, false);
    assert_eq!(found.face.map(|h| h.index), Some(1), "top face");
    assert!(found.edge.is_none() && found.vertex.is_none());
    let edge_mid = at(Vec3::new(5.0, 0.0, 10.0), &scene, &camera);
    let found = pick(&scene, &camera, edge_mid + Vec2::new(0.0, 1.5), false);
    assert_eq!(found.edge.map(|h| h.index), Some(4), "the top front edge");
    let corner = at(Vec3::new(10.0, 0.0, 10.0), &scene, &camera);
    let found = pick(&scene, &camera, corner + Vec2::new(1.0, 1.0), false);
    assert!(found.vertex.is_some());
    let nothing = pick(&scene, &camera, Vec2::new(5.0, 5.0), false);
    assert!(nothing.is_empty());
  }

  #[test]
  fn corners_behind_a_face_are_hidden_unless_wireframe() {
    let scene = scene_with(1, cube_geometry(1, BodyKind::Solid));
    let mut camera = camera();
    // Looking from +x, -2y, +1.5z the corner (0, 10, 0) is the far one and does not line up with a near corner.
    let orientation = crate::viewport::pose::orientation_for_direction(Vec3::new(1.0, -2.0, 1.5));
    let pose = crate::viewport::pose::Pose {
      orientation,
      ..camera.pose()
    };
    camera.jump_to(pose);
    let hidden = at(Vec3::new(0.0, 10.0, 0.0), &scene, &camera);
    let found = pick(&scene, &camera, hidden, false);
    assert!(found.vertex.is_none(), "{found:?}");
    assert!(found.face.is_some(), "the face in front is under the pointer");
    let found = pick(&scene, &camera, hidden, true);
    assert!(
      found.vertex.is_some() && found.face.is_none(),
      "wireframe: vertices pickable, faces not"
    );
  }

  #[test]
  fn a_corner_is_exposed_at_its_pixel_or_beside_an_occluder() {
    let scene = scene_with(1, cube_geometry(1, BodyKind::Solid));
    let mut camera = camera();
    let pose = crate::viewport::pose::Pose {
      orientation: crate::viewport::pose::orientation_for_direction(Vec3::new(1.0, -2.0, 1.5)),
      ..camera.pose()
    };
    camera.jump_to(pose);
    assert!(
      exposed_within(&scene, &camera, Vec3::new(10.0, 0.0, 10.0), 0.0),
      "the near corner"
    );
    assert!(
      !exposed_within(&scene, &camera, Vec3::new(0.0, 10.0, 0.0), 1.0),
      "the far corner, deep inside the silhouette"
    );
    assert!(
      exposed_within(&scene, &camera, Vec3::new(0.0, 10.0, 0.0), 400.0),
      "far enough to leave the cube"
    );
  }

  #[test]
  fn hidden_bodies_are_not_pickable() {
    let mut scene = scene_with(1, cube_geometry(1, BodyKind::Solid));
    scene.apply(SceneUpdate::Layout {
      generation: 2,
      bodies: vec![(BodyId(1), false)],
    });
    let camera = camera();
    let centre = at(Vec3::new(5.0, 5.0, 10.0), &scene, &camera);
    assert!(pick(&scene, &camera, centre, false).is_empty());
  }

  #[test]
  fn the_rules_choose_by_filter_and_priority() {
    let scene = scene_with(1, cube_geometry(1, BodyKind::Solid));
    let hit = |index| Hit {
      body: BodyId(1),
      index,
      distance: 1.0,
    };
    let all = Candidates {
      vertex: Some(hit(3)),
      edge: Some(hit(4)),
      face: Some(hit(1)),
    };
    let pick = |filter, whole| resolve(filter, whole, &all, &scene);
    let (body, face) = (BodyId(1), 1);
    assert_eq!(
      pick(PickFilter::Smart, false),
      Some(SelectionItem::Vertex { body, index: 3 })
    );
    assert_eq!(
      pick(PickFilter::Faces, false),
      Some(SelectionItem::Face { body, index: face })
    );
    assert_eq!(
      pick(PickFilter::Edges, false),
      Some(SelectionItem::Edge { body, index: 4 })
    );
    assert_eq!(
      pick(PickFilter::Vertices, false),
      Some(SelectionItem::Vertex { body, index: 3 })
    );
    assert_eq!(pick(PickFilter::Bodies, false), Some(SelectionItem::Body(body)));
    assert_eq!(
      pick(PickFilter::Smart, true),
      Some(SelectionItem::Body(body)),
      "Alt or double click"
    );
    let no_vertex = Candidates { vertex: None, ..all };
    assert_eq!(
      resolve(PickFilter::Smart, false, &no_vertex, &scene),
      Some(SelectionItem::Edge { body, index: 4 })
    );
    let face_only = Candidates {
      vertex: None,
      edge: None,
      ..all
    };
    assert_eq!(
      resolve(PickFilter::Smart, false, &face_only, &scene),
      Some(SelectionItem::Face { body, index: 1 })
    );
    assert_eq!(resolve(PickFilter::Edges, false, &face_only, &scene), None);
    assert_eq!(resolve(PickFilter::Smart, false, &Candidates::default(), &scene), None);
  }

  #[test]
  fn a_face_of_a_mesh_body_is_the_body() {
    let mut geometry = cube_geometry(1, BodyKind::Mesh);
    geometry.face_ranges.clear();
    let scene = scene_with(4, geometry);
    let face = Candidates {
      face: Some(Hit {
        body: BodyId(4),
        index: 0,
        distance: 0.0,
      }),
      ..Candidates::default()
    };
    assert_eq!(
      resolve(PickFilter::Faces, false, &face, &scene),
      Some(SelectionItem::Body(BodyId(4)))
    );
    let camera = camera();
    let centre = at(Vec3::new(5.0, 5.0, 10.0), &scene, &camera);
    assert!(
      pick(&scene, &camera, centre, false).face.is_some(),
      "mesh triangles are hit as face 0"
    );
  }

  #[test]
  fn segments_are_measured_in_screen_space() {
    let (distance, t) = segment_distance(Vec2::new(5.0, 3.0), Vec2::ZERO, Vec2::new(10.0, 0.0));
    assert!((distance - 3.0).abs() < 1e-6 && (t - 0.5).abs() < 1e-6);
    let (distance, t) = segment_distance(Vec2::new(-4.0, 3.0), Vec2::ZERO, Vec2::new(10.0, 0.0));
    assert!(
      (distance - 5.0).abs() < 1e-6 && t == 0.0,
      "beyond the end the end point counts"
    );
    let (distance, _) = segment_distance(Vec2::new(3.0, 4.0), Vec2::ZERO, Vec2::ZERO);
    assert!((distance - 5.0).abs() < 1e-6, "a zero length segment is a point");
  }

  #[test]
  fn a_ray_hits_a_triangle_from_both_sides_and_misses_beside_it() {
    let triangle = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let down = Ray {
      origin: Vec3::new(0.2, 0.2, 5.0),
      direction: -Vec3::Z,
    };
    assert!((ray_triangle(&down, triangle).unwrap() - 5.0).abs() < 1e-5);
    let up = Ray {
      origin: Vec3::new(0.2, 0.2, -5.0),
      direction: Vec3::Z,
    };
    assert!(ray_triangle(&up, triangle).is_some());
    let beside = Ray {
      origin: Vec3::new(0.9, 0.9, 5.0),
      direction: -Vec3::Z,
    };
    assert!(ray_triangle(&beside, triangle).is_none());
    let behind = Ray {
      origin: Vec3::new(0.2, 0.2, 5.0),
      direction: Vec3::Z,
    };
    assert!(ray_triangle(&behind, triangle).is_none());
    let parallel = Ray {
      origin: Vec3::new(0.2, 0.2, 5.0),
      direction: Vec3::X,
    };
    assert!(ray_triangle(&parallel, triangle).is_none());
  }

  #[test]
  fn the_nearest_item_wins_between_the_origin_quads_and_a_body_also_beside_its_silhouette() {
    use crate::viewport::origin::{OriginPick, OriginView, OriginWanted, origin_pick_at};
    use crate::viewport::origin_pick::origin_pick_in;
    let scene = scene_with(1, cube_geometry(1, BodyKind::Solid));
    let camera = camera();
    let wanted = OriginWanted {
      axes: false,
      planes: true,
    };
    let project = camera.projector(Some(&scene.extent()));
    let half = crate::viewport::gl::passes::plane_half(scene.extent().radius());
    let (mut face_hides, mut silhouette_hides, mut quad_free, mut quad_in_front) = (0, 0, 0, 0);
    for column in (0..800).step_by(3) {
      for row in (0..600).step_by(3) {
        let at = Vec2::new(column as f32 + 0.5, row as f32 + 0.5);
        let ray = camera.ray(at);
        let view = OriginView {
          project: &project,
          ray: &ray,
          at,
          half,
        };
        let quad = origin_pick_at(wanted, &view, None);
        let found = origin_pick_in(&scene, &camera, wanted, at);
        let depth = nearest_body_depth(&scene, &camera, CpuPick { at, wireframe: false });
        let face = nearest_face(&scene, &ray).map(|f| f.2);
        let quad_depth = origin_plane_hit(&ray, half).map(|(_, t)| t);
        match (quad, depth, quad_depth) {
          (Some(_), Some(body), Some(quad_t)) if body <= quad_t + 1e-4 * quad_t.max(1.0) => {
            assert_eq!(found, None, "the body is nearer at {at:?}");
            if face.is_some() {
              face_hides += 1;
            } else {
              silhouette_hides += 1;
            }
          }
          (Some(plane), Some(_), Some(_)) => {
            assert_eq!(found, Some(plane), "the quad is nearer at {at:?}");
            quad_in_front += 1;
          }
          (Some(plane), None, _) => {
            assert_eq!(found, Some(plane));
            quad_free += 1;
          }
          _ => {}
        }
        assert!(!matches!(found, Some(OriginPick::Axis(_))));
      }
    }
    assert!(face_hides > 0, "a cube face in front of a quad");
    assert!(
      silhouette_hides > 0,
      "an edge beside the silhouette in front of a quad (Q-T1)"
    );
    assert!(quad_free > 0, "a quad with no body at all");
    assert!(quad_in_front > 0, "a quad in front of a body");
  }
}
