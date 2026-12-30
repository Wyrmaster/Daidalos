//! The scene as plain data: which bodies are shown with which geometry, and the display options. No GL in here, so
//! building, updating and querying it is unit tested without a context.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use daidalos_model::document::BodyId;
use glam::Mat4;

use super::bounds::Aabb;
use super::geometry::{BodyGeometry, BodyKind};
use super::selection::SelectionItem;

/// How bodies are drawn (AC-2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadingMode {
  /// Faces only.
  Shaded,
  /// Faces and their visible edges.
  ShadedEdges,
  /// Edges only, hidden ones included.
  Wireframe,
  /// Edges only, hidden ones removed: faces fill the depth buffer in the background colour.
  HiddenLine,
}

impl ShadingMode {
  pub const ALL: [Self; 4] = [Self::ShadedEdges, Self::Shaded, Self::Wireframe, Self::HiddenLine];

  pub fn as_str(self) -> &'static str {
    match self {
      Self::Shaded => "shaded",
      Self::ShadedEdges => "shaded-edges",
      Self::Wireframe => "wireframe",
      Self::HiddenLine => "hidden-line",
    }
  }

  pub fn parse(text: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|mode| mode.as_str() == text)
  }

  pub fn label(self) -> &'static str {
    match self {
      Self::Shaded => "Shaded",
      Self::ShadedEdges => "Shaded with Edges",
      Self::Wireframe => "Wireframe",
      Self::HiddenLine => "Hidden Line",
    }
  }

  /// Faces are drawn (lit, or in the background colour for hidden-line).
  pub fn draws_faces(self) -> bool {
    self != Self::Wireframe
  }

  /// Faces are lit; otherwise they only fill the depth buffer.
  pub fn lits_faces(self) -> bool {
    matches!(self, Self::Shaded | Self::ShadedEdges)
  }

  pub fn draws_edges(self) -> bool {
    self != Self::Shaded
  }
}

/// What is shown besides the bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayOptions {
  pub shading: ShadingMode,
  pub grid: bool,
  /// The three origin plane quads: only while a new sketch waits for its plane (FR-18).
  pub planes: bool,
  /// The origin axis or plane under the pointer while a dialog field asks for one (FR-27): drawn highlighted.
  pub origin_hover: Option<super::origin::OriginPick>,
}

impl Default for DisplayOptions {
  fn default() -> Self {
    Self {
      shading: ShadingMode::ShadedEdges,
      grid: true,
      planes: false,
      origin_hover: None,
    }
  }
}

/// One body of the scene.
#[derive(Clone, Debug)]
pub struct SceneBody {
  pub id: BodyId,
  pub geometry: Arc<BodyGeometry>,
  pub visible: bool,
  pub transform: Mat4,
}

/// What the renderer draws for one body.
#[derive(Clone, Debug)]
pub struct Drawable {
  pub id: BodyId,
  pub transform: Mat4,
  pub kind: BodyKind,
}

/// A change of the scene from a tessellation job. Updates of an older job are ignored.
#[derive(Clone, Debug)]
pub enum SceneUpdate {
  /// A new model: which bodies exist and whether they are visible. Bodies not listed are removed; the others keep
  /// showing their old geometry until the new one arrives.
  Layout {
    generation: u64,
    bodies: Vec<(BodyId, bool)>,
  },
  /// The geometry of one body.
  Body {
    generation: u64,
    id: BodyId,
    geometry: Arc<BodyGeometry>,
  },
  /// A body that could not be tessellated.
  Failed {
    generation: u64,
    id: BodyId,
    message: String,
  },
}

impl SceneUpdate {
  pub fn generation(&self) -> u64 {
    match self {
      Self::Layout { generation, .. } | Self::Body { generation, .. } | Self::Failed { generation, .. } => *generation,
    }
  }
}

/// Bodies and display options.
#[derive(Debug, Default)]
pub struct Scene {
  bodies: BTreeMap<BodyId, SceneBody>,
  failures: BTreeMap<BodyId, String>,
  generation: u64,
  /// Bodies the user hid (view state of the session); they stay in the scene and on the GPU.
  hidden: BTreeSet<BodyId>,
  pub options: DisplayOptions,
}

/// Half size of the box the scene occupies when it is empty or small, so the grid and planes stay visible.
pub const MIN_EXTENT: f32 = 50.0;

impl Scene {
  pub fn new() -> Self {
    Self::default()
  }

  pub fn generation(&self) -> u64 {
    self.generation
  }

  pub fn body_count(&self) -> usize {
    self.bodies.len()
  }

  pub fn failures(&self) -> &BTreeMap<BodyId, String> {
    &self.failures
  }

  /// Applies an update; returns whether the scene changed (stale updates change nothing).
  pub fn apply(&mut self, update: SceneUpdate) -> bool {
    if update.generation() < self.generation {
      return false;
    }
    match update {
      SceneUpdate::Layout { generation, bodies } => self.apply_layout(generation, &bodies),
      SceneUpdate::Body { id, geometry, .. } => self.set_geometry(id, geometry),
      SceneUpdate::Failed { id, message, .. } => {
        self.failures.insert(id, message);
        true
      }
    }
  }

  fn apply_layout(&mut self, generation: u64, bodies: &[(BodyId, bool)]) -> bool {
    self.generation = generation;
    self.failures.clear();
    self
      .bodies
      .retain(|id, _| bodies.iter().any(|(listed, _)| listed == id));
    for (id, visible) in bodies {
      if let Some(body) = self.bodies.get_mut(id) {
        body.visible = *visible && !self.hidden.contains(id);
      }
    }
    true
  }

  fn set_geometry(&mut self, id: BodyId, geometry: Arc<BodyGeometry>) -> bool {
    self.failures.remove(&id);
    let visible = !self.hidden.contains(&id) && self.bodies.get(&id).is_none_or(|body| body.visible);
    self.bodies.insert(
      id,
      SceneBody {
        id,
        geometry,
        visible,
        transform: Mat4::IDENTITY,
      },
    );
    true
  }

  /// Hides exactly these bodies (and shows the others); returns whether a body changed.
  pub fn set_hidden(&mut self, hidden: impl IntoIterator<Item = BodyId>) -> bool {
    self.hidden = hidden.into_iter().collect();
    let mut changed = false;
    for body in self.bodies.values_mut() {
      let visible = !self.hidden.contains(&body.id);
      changed |= body.visible != visible;
      body.visible = visible;
    }
    changed
  }

  pub fn bodies(&self) -> impl Iterator<Item = &SceneBody> {
    self.bodies.values()
  }

  /// The visible bodies in a stable order.
  pub fn drawables(&self) -> Vec<Drawable> {
    self
      .bodies
      .values()
      .filter(|body| body.visible)
      .map(|body| Drawable {
        id: body.id,
        transform: body.transform,
        kind: body.geometry.kind,
      })
      .collect()
  }

  /// `(body, revision)` of every body that has to be on the GPU (all, also hidden ones: showing is then free).
  pub fn revisions(&self) -> Vec<(BodyId, u64)> {
    self
      .bodies
      .values()
      .map(|body| (body.id, body.geometry.revision))
      .collect()
  }

  /// A body of the scene, visible or not.
  pub fn body(&self, id: BodyId) -> Option<&SceneBody> {
    self.bodies.get(&id)
  }

  pub fn geometry(&self, id: BodyId) -> Option<&Arc<BodyGeometry>> {
    self.bodies.get(&id).map(|body| &body.geometry)
  }

  /// The box around the visible bodies; empty when there are none.
  pub fn bounds(&self) -> Aabb {
    let mut bounds = Aabb::EMPTY;
    for body in self.bodies.values().filter(|body| body.visible) {
      for corner in body.geometry.bounds.corners() {
        bounds.include(body.transform.transform_point3(corner));
      }
    }
    bounds
  }

  /// The box around the selected items in world space; empty when nothing is selected or the items are gone.
  pub fn selection_bounds(&self, items: &[SelectionItem]) -> Aabb {
    let mut bounds = Aabb::EMPTY;
    for item in items {
      let Some(body) = item.body().and_then(|id| self.bodies.get(&id)) else {
        continue;
      };
      let local = match *item {
        SelectionItem::Face { index, .. } => body.geometry.face_bounds(index),
        SelectionItem::Edge { index, .. } => body.geometry.edge_bounds(index),
        SelectionItem::Vertex { index, .. } => Aabb::from_points(body.geometry.points.get(index as usize).copied()),
        _ => body.geometry.bounds,
      };
      if !local.is_empty() {
        local
          .corners()
          .into_iter()
          .for_each(|corner| bounds.include(body.transform.transform_point3(corner)));
      }
    }
    bounds
  }

  /// The box the grid, planes, axes and clip planes are sized for: the model, the origin and at least `MIN_EXTENT`.
  pub fn extent(&self) -> Aabb {
    let bounds = self.bounds();
    if bounds.is_empty() {
      return Aabb::EMPTY.at_least(MIN_EXTENT);
    }
    bounds.at_least(MIN_EXTENT * 0.1)
  }
}

/// Spacing of the grid lines for a view where one pixel is `pixel_size` mm: lines about 40 pixels apart, in decades. The
/// fine lines fade out as they get closer and give way to the coarse ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLevels {
  pub fine: f32,
  pub coarse: f32,
  pub fine_alpha: f32,
}

pub const GRID_PIXELS: f32 = 40.0;

pub fn grid_levels(pixel_size: f32) -> GridLevels {
  let wanted = (pixel_size.max(1e-6) * GRID_PIXELS).log10();
  let floor = wanted.floor();
  GridLevels {
    fine: 10.0_f32.powf(floor),
    coarse: 10.0_f32.powf(floor + 1.0),
    fine_alpha: 1.0 - (wanted - floor),
  }
}

/// Half size of the grid square: three times the radius of the scene, at least 100 mm.
pub fn grid_half_size(extent: &Aabb) -> f32 {
  (extent.radius() * 3.0).max(100.0)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::geometry::Vertex;

  fn body(id: u64, revision: u64, min: [f32; 3], max: [f32; 3]) -> SceneUpdate {
    SceneUpdate::Body {
      generation: 1,
      id: BodyId(id),
      geometry: Arc::new(BodyGeometry {
        vertices: vec![Vertex::default()],
        bounds: Aabb::from_points([min, max]),
        ..BodyGeometry::blank(revision, BodyKind::Solid)
      }),
    }
  }

  fn layout(generation: u64, ids: &[(u64, bool)]) -> SceneUpdate {
    SceneUpdate::Layout {
      generation,
      bodies: ids.iter().map(|(id, visible)| (BodyId(*id), *visible)).collect(),
    }
  }

  #[test]
  fn layout_then_bodies_fill_the_scene_and_bounds_follow() {
    let mut scene = Scene::new();
    assert!(scene.bounds().is_empty());
    scene.apply(layout(1, &[(1, true), (2, true)]));
    scene.apply(body(1, 10, [0.0; 3], [10.0; 3]));
    scene.apply(body(2, 11, [20.0; 3], [30.0; 3]));
    assert_eq!(scene.body_count(), 2);
    assert_eq!(scene.bounds().max.x, 30.0);
    assert_eq!(scene.drawables().len(), 2);
    assert_eq!(scene.revisions().len(), 2);
  }

  #[test]
  fn a_new_layout_removes_bodies_but_keeps_old_geometry_until_the_new_arrives() {
    let mut scene = Scene::new();
    scene.apply(layout(1, &[(1, true), (2, true)]));
    scene.apply(body(1, 10, [0.0; 3], [1.0; 3]));
    scene.apply(body(2, 11, [0.0; 3], [1.0; 3]));
    scene.apply(layout(2, &[(2, false), (3, true)]));
    assert_eq!(scene.body_count(), 1, "body 1 is gone, body 3 has no geometry yet");
    assert!(scene.drawables().is_empty(), "body 2 is hidden by the new layout");
    assert_eq!(scene.geometry(BodyId(2)).unwrap().revision, 11);
  }

  #[test]
  fn updates_of_an_older_job_are_ignored() {
    let mut scene = Scene::new();
    scene.apply(layout(5, &[(1, true)]));
    assert!(!scene.apply(layout(4, &[(9, true)])));
    assert!(!scene.apply(SceneUpdate::Failed {
      generation: 4,
      id: BodyId(1),
      message: "x".into()
    }));
    assert_eq!(scene.generation(), 5);
    assert!(scene.failures().is_empty());
  }

  #[test]
  fn a_failure_is_kept_until_the_body_arrives_or_the_next_layout() {
    let mut scene = Scene::new();
    scene.apply(layout(1, &[(1, true)]));
    scene.apply(SceneUpdate::Failed {
      generation: 1,
      id: BodyId(1),
      message: "bad".into(),
    });
    assert_eq!(scene.failures().len(), 1);
    scene.apply(body(1, 1, [0.0; 3], [1.0; 3]));
    assert!(scene.failures().is_empty());
    scene.apply(SceneUpdate::Failed {
      generation: 1,
      id: BodyId(1),
      message: "bad".into(),
    });
    scene.apply(layout(2, &[(1, true)]));
    assert!(scene.failures().is_empty());
  }

  #[test]
  fn hiding_a_body_removes_it_from_drawables_and_bounds_not_from_the_gpu_list() {
    let mut scene = Scene::new();
    scene.apply(layout(1, &[(1, true)]));
    scene.apply(body(1, 1, [0.0; 3], [5.0; 3]));
    assert_eq!(scene.drawables().len(), 1);
    scene.apply(layout(2, &[(1, false)]));
    assert!(scene.drawables().is_empty());
    assert!(scene.bounds().is_empty());
    assert_eq!(scene.revisions().len(), 1);
  }

  #[test]
  fn the_bounds_of_a_selection_cover_faces_edges_vertices_and_bodies() {
    use crate::viewport::geometry::Segment;
    let mut scene = Scene::new();
    scene.apply(layout(1, &[(1, true)]));
    scene.apply(SceneUpdate::Body {
      generation: 1,
      id: BodyId(1),
      geometry: Arc::new(BodyGeometry {
        vertices: vec![
          Vertex {
            position: [0.0, 0.0, 0.0],
            normal: [0.0; 3],
          },
          Vertex {
            position: [4.0, 0.0, 0.0],
            normal: [0.0; 3],
          },
          Vertex {
            position: [0.0, 6.0, 0.0],
            normal: [0.0; 3],
          },
        ],
        indices: vec![0, 1, 2],
        face_ranges: std::iter::once(0..3).collect(),
        segments: vec![Segment {
          a: [0.0, 0.0, 1.0],
          b: [0.0, 0.0, 9.0],
        }],
        edge_ranges: std::iter::once(0..1).collect(),
        points: vec![[2.0, 2.0, 2.0]],
        bounds: Aabb::from_points([[0.0; 3], [10.0; 3]]),
        ..BodyGeometry::blank(1, BodyKind::Solid)
      }),
    });
    let id = BodyId(1);
    let bounds = |items: &[SelectionItem]| scene.selection_bounds(items);
    assert_eq!(
      bounds(&[SelectionItem::Face { body: id, index: 0 }]).max,
      glam::Vec3::new(4.0, 6.0, 0.0)
    );
    assert_eq!(bounds(&[SelectionItem::Edge { body: id, index: 0 }]).max.z, 9.0);
    assert_eq!(
      bounds(&[SelectionItem::Vertex { body: id, index: 0 }]).min,
      glam::Vec3::splat(2.0)
    );
    assert_eq!(bounds(&[SelectionItem::Body(id)]).max, glam::Vec3::splat(10.0));
    let both = bounds(&[SelectionItem::Vertex { body: id, index: 0 }, SelectionItem::Body(id)]);
    assert_eq!(both.min, glam::Vec3::ZERO);
    assert!(bounds(&[]).is_empty());
    assert!(
      bounds(&[SelectionItem::Face {
        body: BodyId(9),
        index: 0
      }])
      .is_empty(),
      "a body that is gone"
    );
    assert!(
      bounds(&[SelectionItem::Face { body: id, index: 5 }]).is_empty(),
      "a face that is gone"
    );
  }

  #[test]
  fn the_extent_of_an_empty_scene_is_a_usable_box() {
    let extent = Scene::new().extent();
    assert!(!extent.is_empty() && extent.radius() > 50.0);
    assert!(grid_half_size(&extent) >= 100.0);
  }

  #[test]
  fn shading_modes_round_trip_and_describe_their_passes() {
    for mode in ShadingMode::ALL {
      assert_eq!(ShadingMode::parse(mode.as_str()), Some(mode));
    }
    assert_eq!(ShadingMode::parse("nonsense"), None);
    assert!(ShadingMode::Shaded.draws_faces() && !ShadingMode::Shaded.draws_edges());
    assert!(!ShadingMode::Wireframe.draws_faces() && ShadingMode::Wireframe.draws_edges());
    assert!(ShadingMode::HiddenLine.draws_faces() && !ShadingMode::HiddenLine.lits_faces());
    assert!(ShadingMode::ShadedEdges.lits_faces() && ShadingMode::ShadedEdges.draws_edges());
  }

  #[test]
  fn grid_spacing_adapts_to_the_zoom_in_decades() {
    let a = grid_levels(0.1);
    assert!((a.fine - 1.0).abs() < 1e-5 && (a.coarse - 10.0).abs() < 1e-4);
    let b = grid_levels(1.0);
    assert!((b.fine - 10.0).abs() < 1e-4);
    assert!(b.fine_alpha >= 0.0 && b.fine_alpha <= 1.0);
    // Zooming out within a decade fades the fine lines out.
    assert!(grid_levels(0.12).fine_alpha > grid_levels(0.2).fine_alpha);
    assert!(grid_levels(0.0).fine.is_finite());
  }
}
