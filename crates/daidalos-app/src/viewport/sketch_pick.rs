//! Picking the geometry of finished sketches in the viewport (FR-14, AC-14.1, AC-14.2, AC-14.6; pure). Vertices and
//! edges are found in screen space, as the pointer sees them, so they can be picked at any orbit angle (also a sketch seen
//! edge-on) and also where a body lies in front of them; a profile is found by the ray (`profile_pick`). `combine` ranks
//! these hits with what the body picker found.

use daidalos_model::document::StepId;
use daidalos_model::rebuild::{Model, SketchOutput};
use daidalos_sketch::EntityKind;
use glam::{Vec2, Vec3};

use super::camera::Ray;
use super::picking::{EDGE_TOLERANCE, VERTEX_TOLERANCE, segment_distance};
use super::profile_pick::pick_profile_depth;
use super::selection::{PickFilter, SelectionItem};
use crate::sketching::geom::sample;
use crate::tools::overlay::SketchFrame;

/// What the pointer is on among the visible, finished sketches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SketchHits {
  /// A point entity (end point or centre) within a few pixels.
  pub vertex: Option<SelectionItem>,
  /// A curve within a few pixels.
  pub edge: Option<SelectionItem>,
  /// The profile under the pointer and its distance from the eye.
  pub profile: Option<(f32, SelectionItem)>,
}

/// What the body picker found at the pointer, by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyHits {
  pub vertex: Option<SelectionItem>,
  pub edge: Option<SelectionItem>,
  pub face: Option<SelectionItem>,
  /// The distance of that face from the eye.
  pub face_depth: Option<f32>,
}

/// The nearest of the screen distances (a candidate is kept only below `limit`).
fn nearer(best: &mut Option<(f32, SelectionItem)>, distance: f32, limit: f32, item: SelectionItem) {
  if distance < limit && best.is_none_or(|(known, _)| distance < known) {
    *best = Some((distance, item));
  }
}

fn polyline_distance(at: Vec2, points: &[Option<Vec2>]) -> f32 {
  points
    .windows(2)
    .filter_map(|pair| Some(segment_distance(at, pair[0]?, pair[1]?).0))
    .fold(f32::INFINITY, f32::min)
}

/// The box in the sketch plane that holds all points of the sketch and every round shape around them.
fn plane_box(output: &SketchOutput) -> Option<((f64, f64), (f64, f64))> {
  let points: Vec<(f64, f64)> = output
    .sketch
    .entities()
    .filter(|(_, entity)| matches!(entity.kind, EntityKind::Point { .. }))
    .filter_map(|(id, _)| output.sketch.point(id).ok())
    .collect();
  let first = *points.first()?;
  let (min, max) = points.iter().fold((first, first), |(lo, hi), p| {
    ((lo.0.min(p.0), lo.1.min(p.1)), (hi.0.max(p.0), hi.1.max(p.1)))
  });
  let radius = |(id, entity): (daidalos_sketch::EntityId, &daidalos_sketch::Entity)| match entity.kind {
    EntityKind::Circle { .. } | EntityKind::Arc { .. } => output.sketch.radius(id).unwrap_or(0.0),
    _ => 0.0,
  };
  let reach = output.sketch.entities().map(radius).fold(0.0, f64::max) + (max.0 - min.0).hypot(max.1 - min.1) * 0.5;
  Some(((min.0 - reach, min.1 - reach), (max.0 + reach, max.1 + reach)))
}

/// Whether the pointer can be near any geometry of the sketch: the screen box of `plane_box`, widened by the pick
/// tolerance. A corner behind the camera disables the test (true).
fn near_sketch(output: &SketchOutput, project: &dyn Fn(Vec3) -> Option<Vec2>, at: Vec2) -> bool {
  let Some((low, high)) = plane_box(output) else {
    return false;
  };
  let frame = SketchFrame::from_plane(&output.plane);
  let corners = [(low.0, low.1), (high.0, low.1), (high.0, high.1), (low.0, high.1)]
    .map(|(u, v)| project(frame.to_world(u, v).as_vec3()));
  let Some(pixels) = corners.into_iter().collect::<Option<Vec<Vec2>>>() else {
    return true;
  };
  let pad = Vec2::splat(EDGE_TOLERANCE);
  let lower = pixels.iter().fold(Vec2::splat(f32::MAX), |acc, p| acc.min(*p)) - pad;
  let upper = pixels.iter().fold(Vec2::splat(f32::MIN), |acc, p| acc.max(*p)) + pad;
  at.cmpge(lower).all() && at.cmple(upper).all()
}

/// The vertex and the edge of the sketches `pickable` that are nearest to the pointer `at`; `project` gives the pixel of a
/// world point.
fn nearest_elements(
  model: &Model,
  pickable: &[StepId],
  project: &dyn Fn(Vec3) -> Option<Vec2>,
  at: Vec2,
) -> (Option<SelectionItem>, Option<SelectionItem>) {
  let (mut vertex, mut edge) = (None, None);
  let mut pixels: Vec<Option<Vec2>> = Vec::new();
  for (step, output) in model.sketch_outputs().filter(|(step, _)| pickable.contains(step)) {
    if !near_sketch(output, project, at) {
      continue;
    }
    let frame = SketchFrame::from_plane(&output.plane);
    let screen = |(u, v): (f64, f64)| project(frame.to_world(u, v).as_vec3());
    for (id, entity) in output.sketch.entities() {
      let item = SelectionItem::SketchElement {
        sketch: step.0,
        element: id.index() as u64,
      };
      if matches!(entity.kind, EntityKind::Point { .. }) {
        if let Some(pixel) = output.sketch.point(id).ok().and_then(screen) {
          nearer(&mut vertex, pixel.distance(at), VERTEX_TOLERANCE, item);
        }
        continue;
      }
      pixels.clear();
      pixels.extend(sample(&output.sketch, id).into_iter().map(screen));
      nearer(&mut edge, polyline_distance(at, &pixels), EDGE_TOLERANCE, item);
    }
  }
  (vertex.map(|(_, item)| item), edge.map(|(_, item)| item))
}

/// The sketch geometry under the pointer `at`: `project` gives the pixel of a world point, `ray` is the pointer's ray. The
/// profile is looked for only where no vertex or edge was found (they rank above it).
pub fn sketch_hits(
  model: &Model,
  pickable: &[StepId],
  (project, ray): (&dyn Fn(Vec3) -> Option<Vec2>, &Ray),
  at: Vec2,
) -> SketchHits {
  if pickable.is_empty() {
    return SketchHits::default();
  }
  let (vertex, edge) = nearest_elements(model, pickable, project, at);
  let profile = if vertex.is_none() && edge.is_none() {
    pick_profile_depth(model, pickable, ray.origin, ray.direction)
  } else {
    None
  };
  SketchHits { vertex, edge, profile }
}

/// A profile that lies in the surface of a face (a sketch drawn on it) is not behind it: allow this much, relative.
const COPLANAR_SLACK: f32 = 1e-3;

/// A profile wins over the face of a body when nothing is in front of it.
fn profile_in_front(profile_depth: f32, face_depth: Option<f32>) -> bool {
  face_depth.is_none_or(|face| profile_depth <= face + COPLANAR_SLACK * face.max(1.0))
}

/// Whether sketch geometry is looked for at all: only for the user's own Smart filter, not for a filter that a tool field
/// pushed (`pushed`: the viewport's filter stack is not empty), whatever its kind.
pub fn takes_sketch(filter: PickFilter, pushed: bool) -> bool {
  filter == PickFilter::Smart && !pushed
}

/// What a click or hover picks when body and sketch hits both exist. Only the user's own Smart filter takes sketch geometry;
/// every other filter, and so every tool field (which pushes its own), takes the body's hit only. Smart: a body vertex, a
/// body edge, a sketch vertex, a sketch edge, then a profile that nothing hides, else the face. A sketch vertex or edge is
/// taken also where a body lies in front of it (AC-14.6) but never over a body vertex or edge under the pointer; a profile is
/// a surface and is not taken through a body.
pub fn combine(filter: PickFilter, body: &BodyHits, sketch: &SketchHits) -> Option<SelectionItem> {
  match filter {
    PickFilter::Edges => body.edge,
    PickFilter::Vertices => body.vertex,
    PickFilter::Smart => body
      .vertex
      .or(body.edge)
      .or(sketch.vertex)
      .or(sketch.edge)
      .or_else(|| match sketch.profile {
        Some((depth, profile)) if profile_in_front(depth, body.face_depth.filter(|_| body.face.is_some())) => {
          Some(profile)
        }
        _ => body.face,
      }),
    PickFilter::Faces | PickFilter::Bodies | PickFilter::Profiles => body.face,
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::camera::Camera;
  use crate::viewport::demo::build_demo;

  /// A camera looking down onto the demo sketch (a 40 x 20 rectangle), 100 x 100 pixels.
  fn view(model: &Model) -> (Camera, StepId) {
    let (step, output) = model.sketch_outputs().next().unwrap();
    let frame = SketchFrame::from_plane(&output.plane);
    let mut camera = Camera::default();
    camera.set_size(400.0, 300.0);
    camera.set_orientation(frame.view_orientation());
    (camera, step)
  }

  fn hits_at(model: &Model, camera: &Camera, step: StepId, at: Vec2) -> SketchHits {
    let project = camera.projector(None);
    sketch_hits(model, &[step], (&project, &camera.ray(at)), at)
  }

  fn pixel_of(camera: &Camera, model: &Model, uv: (f64, f64)) -> Vec2 {
    let (_, output) = model.sketch_outputs().next().unwrap();
    let frame = SketchFrame::from_plane(&output.plane);
    camera.project(frame.to_world(uv.0, uv.1).as_vec3(), None).unwrap()
  }

  #[test]
  fn a_corner_an_edge_and_the_inside_are_found_and_the_outside_is_not() {
    let model = build_demo("block").unwrap();
    let (camera, step) = view(&model);
    let corner = pixel_of(&camera, &model, (-20.0, -10.0));
    let middle = pixel_of(&camera, &model, (0.0, -10.0));
    let inside = pixel_of(&camera, &model, (0.0, 0.0));
    let outside = pixel_of(&camera, &model, (0.0, 30.0));
    let corner_hits = hits_at(&model, &camera, step, corner);
    assert!(matches!(corner_hits.vertex, Some(SelectionItem::SketchElement { .. })));
    assert!(matches!(corner_hits.profile, Some((_, SelectionItem::Profile { .. }))) || corner_hits.edge.is_some());
    let edge_hits = hits_at(&model, &camera, step, middle);
    assert!(edge_hits.vertex.is_none() && edge_hits.edge.is_some(), "{edge_hits:?}");
    let inside_hits = hits_at(&model, &camera, step, inside);
    assert!(inside_hits.vertex.is_none() && inside_hits.edge.is_none());
    assert!(inside_hits.profile.is_some());
    assert_eq!(hits_at(&model, &camera, step, outside), SketchHits::default());
    assert_eq!(
      sketch_hits(&model, &[], (&camera.projector(None), &camera.ray(middle)), middle),
      SketchHits::default(),
      "a hidden sketch is not picked"
    );
  }

  #[test]
  fn an_edge_is_found_when_the_sketch_is_seen_edge_on() {
    let model = build_demo("block").unwrap();
    let (mut camera, step) = view(&model);
    let (_, output) = model.sketch_outputs().next().unwrap();
    let frame = SketchFrame::from_plane(&output.plane);
    // The eye in the plane of the sketch: the rectangle is a line on the screen.
    camera.set_orientation(glam::Quat::from_mat3(&glam::Mat3::from_cols(
      frame.x.as_vec3(),
      frame.normal().as_vec3(),
      -frame.y.as_vec3(),
    )));
    let at = pixel_of(&camera, &model, (0.0, -10.0));
    let hits = hits_at(&model, &camera, step, at);
    assert!(hits.edge.is_some() || hits.vertex.is_some(), "{hits:?}");
  }

  fn item(element: u64) -> SelectionItem {
    SelectionItem::SketchElement { sketch: 1, element }
  }

  fn body_item(index: u32) -> SelectionItem {
    SelectionItem::Face {
      body: daidalos_model::document::BodyId(1),
      index,
    }
  }

  #[test]
  fn a_tool_field_never_takes_sketch_geometry_not_even_with_the_smart_filter() {
    use crate::forms::capture::{PickRules, filter_for, filter_with};
    use crate::forms::field::RefKind;
    // The fillet edge field with the face-edges rule pushes Smart; the point and plain edge fields push Vertices, Edges.
    let fillet = filter_with(
      RefKind::Edge,
      PickRules {
        tangent_chain: true,
        face_edges: true,
      },
    )
    .unwrap();
    assert_eq!(fillet, PickFilter::Smart);
    for filter in [
      fillet,
      filter_for(RefKind::Edge).unwrap(),
      filter_for(RefKind::Point).unwrap(),
    ] {
      assert!(!takes_sketch(filter, true), "{filter:?} pushed by a field");
    }
    assert!(takes_sketch(PickFilter::Smart, false), "the user's own Smart filter");
    assert!(
      !takes_sketch(PickFilter::Edges, false),
      "the toolbar's Edges filter is body only"
    );
    assert!(!takes_sketch(PickFilter::Vertices, false));
    // A nearby sketch edge with a body edge under the pointer: the field gets the body edge; without one, nothing.
    let near_sketch_edge = SketchHits {
      edge: Some(item(2)),
      ..SketchHits::default()
    };
    assert_eq!(
      combine(PickFilter::Edges, &BodyHits::default(), &near_sketch_edge),
      None
    );
  }

  #[test]
  fn the_rules_rank_vertex_edge_and_surface_and_a_body_in_front_hides_only_the_profile() {
    let profile = SelectionItem::Profile { sketch: 1, profile: 7 };
    let sketch = SketchHits {
      vertex: Some(item(1)),
      edge: Some(item(2)),
      profile: Some((10.0, profile)),
    };
    let face = BodyHits {
      face: Some(body_item(0)),
      face_depth: Some(5.0),
      ..BodyHits::default()
    };
    assert_eq!(
      combine(PickFilter::Smart, &face, &sketch),
      Some(item(1)),
      "a vertex through a body"
    );
    let body_edge = BodyHits {
      edge: Some(SelectionItem::Edge {
        body: daidalos_model::document::BodyId(1),
        index: 3,
      }),
      ..face
    };
    assert_eq!(
      combine(PickFilter::Smart, &body_edge, &sketch),
      body_edge.edge,
      "a body edge beats a sketch vertex and edge"
    );
    let edge_only = SketchHits { vertex: None, ..sketch };
    assert_eq!(combine(PickFilter::Smart, &face, &edge_only), Some(item(2)));
    let surface_only = SketchHits {
      vertex: None,
      edge: None,
      ..sketch
    };
    assert_eq!(
      combine(PickFilter::Smart, &face, &surface_only),
      face.face,
      "the face in front of the profile wins"
    );
    let behind = BodyHits {
      face_depth: Some(20.0),
      ..face
    };
    assert_eq!(combine(PickFilter::Smart, &behind, &surface_only), Some(profile));
    let on_the_face = BodyHits {
      face_depth: Some(10.0),
      ..face
    };
    assert_eq!(
      combine(PickFilter::Smart, &on_the_face, &surface_only),
      Some(profile),
      "a sketch drawn on the face is on top"
    );
    let vertex_of_body = BodyHits {
      vertex: Some(SelectionItem::Vertex {
        body: daidalos_model::document::BodyId(1),
        index: 0,
      }),
      ..face
    };
    assert_eq!(
      combine(PickFilter::Smart, &vertex_of_body, &sketch),
      vertex_of_body.vertex
    );
    assert_eq!(
      combine(PickFilter::Edges, &face, &sketch),
      None,
      "a tool field takes body edges only"
    );
    assert_eq!(combine(PickFilter::Vertices, &face, &sketch), None);
    assert_eq!(combine(PickFilter::Edges, &body_edge, &sketch), body_edge.edge);
    assert_eq!(combine(PickFilter::Faces, &face, &sketch), face.face);
    assert_eq!(
      combine(PickFilter::Smart, &BodyHits::default(), &SketchHits::default()),
      None
    );
  }

  #[test]
  fn a_circle_is_picked_on_its_line_and_its_centre_as_a_vertex() {
    let model = build_demo("solids").unwrap();
    let (step, output) = model
      .sketch_outputs()
      .find(|(_, output)| {
        output
          .sketch
          .entities()
          .any(|(_, entity)| matches!(entity.kind, EntityKind::Circle { .. }))
      })
      .unwrap();
    let frame = SketchFrame::from_plane(&output.plane);
    let mut camera = Camera::default();
    camera.set_size(400.0, 300.0);
    camera.set_orientation(frame.view_orientation());
    camera.zoom(0.125, None);
    let (circle, radius) = output
      .sketch
      .entities()
      .find(|(_, entity)| matches!(entity.kind, EntityKind::Circle { .. }))
      .map(|(id, _)| (id, output.sketch.radius(id).unwrap()))
      .unwrap();
    let at = |uv: (f64, f64)| camera.project(frame.to_world(uv.0, uv.1).as_vec3(), None).unwrap();
    let project = camera.projector(None);
    let on_line = at((0.0, radius));
    let hits = sketch_hits(&model, &[step], (&project, &camera.ray(on_line)), on_line);
    assert_eq!(
      hits.edge,
      Some(SelectionItem::SketchElement {
        sketch: step.0,
        element: circle.index() as u64
      })
    );
    let centre = at((0.0, 0.0));
    let hits = sketch_hits(&model, &[step], (&project, &camera.ray(centre)), centre);
    assert!(hits.vertex.is_some(), "the centre of the circle is a vertex: {hits:?}");
    assert!(
      hits.profile.is_none(),
      "a vertex ranks above the profile, which is not looked for"
    );
    let inside = at((0.0, radius * 0.5));
    let hits = sketch_hits(&model, &[step], (&project, &camera.ray(inside)), inside);
    assert!(hits.profile.is_some(), "the disk is a profile");
  }

  /// Tester (T-84 attack): the hover of a dense finished sketch (1600 circles) must not freeze the pointer (debug
  /// build: ~25 ms; release is far less).
  #[test]
  fn hover_on_a_dense_sketch_stays_fast() {
    use crate::viewport::demo::rebuild;
    use daidalos_model::document::{Document, OriginPlane, PlaneRef, SketchStep, StepKind};
    use daidalos_model::rebuild::Engine;
    use daidalos_sketch::Sketch;
    use std::time::Instant;
    let mut sketch = Sketch::new();
    for i in 0..40 {
      for j in 0..40 {
        let centre = sketch.add_point(f64::from(i) * 5.0, f64::from(j) * 5.0).unwrap();
        sketch.add_circle(centre, 1.5).unwrap();
      }
    }
    let mut builder = Document::builder();
    let step = StepKind::Sketch(SketchStep {
      plane: PlaneRef::Origin { plane: OriginPlane::Xy },
      sketch: sketch.to_data(),
      bindings: Vec::new(),
      projected_edges: Vec::new(),
    });
    let id = builder.step(Some("dense".into()), step).unwrap();
    let engine = Engine::new();
    let model = rebuild(&engine, &builder.snapshot().unwrap());
    let (_, output) = model.sketch_outputs().next().unwrap();
    let frame = SketchFrame::from_plane(&output.plane);
    let mut camera = Camera::default();
    camera.set_size(400.0, 300.0);
    camera.set_orientation(frame.view_orientation());
    let project = camera.projector(None);
    let at = Vec2::new(200.0, 150.0);
    let started = Instant::now();
    for _ in 0..20 {
      let _ = sketch_hits(&model, &[id], (&project, &camera.ray(at)), at);
    }
    let each = started.elapsed() / 20;
    eprintln!("dense hover: {each:?} per pointer move");
    assert!(each.as_millis() < 250, "{each:?}");
  }
}
