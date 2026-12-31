//! The Project tool and the projected geometry of a sketch (T-37, AC-3.7). With the tool on, a click on a face or edge of a
//! body (the dimmed model stays pickable) adds the edge, or the edges around the face, to `SketchStep::projected_edges`
//! as one undo step ("Sketch: Project"). The rebuild turns them into curves in the sketch plane that follow the body;
//! they are drawn violet and dash-dot, snap, take part in profiles, and are removed with Delete (one undo step).
//!
//! The projected curves are real (not construction) geometry of the rebuilt sketch, so a profile that contains them can
//! be extruded; the sketch cannot constrain or move them.

use std::sync::Arc;

use daidalos_model::document::{BodyId, Document, StepId, StepKind};
use glam::{Vec2, Vec3};

use crate::sketching::commit::{add_projected_edges, remove_projected_edge};
use crate::sketching::draw::{Ctx, DrawResult, Drawing, Input, Outcome};
use crate::sketching::reference::{body_key, body_lines, nearest};
use crate::sketching::snap::Snapped;
use crate::sketching::work::Work;
use crate::tools::command::Command;
use crate::tools::overlay::{Anchor, FieldBox, OverlayItem, Stroke};
use crate::tools::tool::ToolHost;
use crate::viewport::geometry::BodyGeometry;
use crate::viewport::selection::{PickFilter, SelectionItem};

pub const ID: &str = "project";

/// The marker drawing of the tool: the clicks are handled by the sketch tool, because they pick body geometry in the
/// viewport and not a point of the sketch.
pub struct Project;

impl Drawing for Project {
  fn id(&self) -> &'static str {
    ID
  }

  fn hint(&self) -> String {
    "Project: click an edge or a face of a body to project it into the sketch. Esc leaves.".into()
  }

  fn is_busy(&self) -> bool {
    false
  }

  fn input(&mut self, _: Input, _: &mut Ctx) -> DrawResult {
    Ok(Outcome::Ignored)
  }

  fn overlay(&self, _: &Ctx) -> Vec<OverlayItem> {
    Vec::new()
  }

  fn readout(&self, _: &Ctx) -> Option<Vec<FieldBox>> {
    None
  }

  fn pointer(&self) -> Option<&Snapped> {
    None
  }

  fn reset(&mut self) {}
}

/// The world polylines of an edge of a body, as overlay items.
fn edge_items(geometry: &BodyGeometry, edge: usize, stroke: Stroke) -> Vec<OverlayItem> {
  let Some(range) = geometry.edge_ranges.get(edge) else {
    return Vec::new();
  };
  geometry
    .segments
    .get(range.start as usize..range.end as usize)
    .unwrap_or_default()
    .iter()
    .map(|segment| OverlayItem::Polyline {
      points: vec![
        Anchor::World(Vec3::from(segment.a)),
        Anchor::World(Vec3::from(segment.b)),
      ],
      closed: false,
      stroke,
    })
    .collect()
}

fn geometry_of(host: &dyn ToolHost, body: BodyId) -> Option<Arc<BodyGeometry>> {
  host
    .visible_geometry()
    .into_iter()
    .find(|(id, _)| *id == body)
    .map(|(_, geometry)| geometry)
}

/// The key of the `source`th projected edge of a sketch step in the document.
fn projected_key(document: &Document, step: StepId, source: usize) -> Option<String> {
  match document.step(step).map(|found| &found.kind) {
    Some(StepKind::Sketch(sketch)) => sketch.projected_edges.get(source).map(|edge| edge.key.clone()),
    _ => None,
  }
}

impl Work {
  /// Whether the Project tool is the active one.
  pub fn is_project(&self) -> bool {
    self.drawing.as_ref().is_some_and(|drawing| drawing.id() == ID)
  }

  /// The highlight of what a click at `at` would project.
  fn project_items(&self, at: Vec2, host: &dyn ToolHost) -> Vec<OverlayItem> {
    let Some(item) = host.pick_item(at, PickFilter::Smart) else {
      return Vec::new();
    };
    match item {
      SelectionItem::Edge { body, index } => geometry_of(host, body)
        .map(|geometry| edge_items(&geometry, index as usize, Stroke::Hover))
        .unwrap_or_default(),
      SelectionItem::Face { body, index } => {
        let (Some(geometry), Some(model)) = (geometry_of(host, body), host.model()) else {
          return Vec::new();
        };
        model
          .face_edges(body, index as usize)
          .unwrap_or_default()
          .into_iter()
          .flat_map(|edge| edge_items(&geometry, edge, Stroke::Hover))
          .collect()
      }
      _ => Vec::new(),
    }
  }

  /// The pointer moved with the Project tool on: the edges under it light up (when it moved a few pixels).
  pub fn project_hover(&mut self, host: &dyn ToolHost) {
    let Some(at) = self.pixel else {
      return;
    };
    if self.project_pixel.is_some_and(|last| last.distance(at) < 2.0) {
      return;
    }
    self.project_pixel = Some(at);
    self.project_hover = self.project_items(at, host);
  }

  /// A click with the Project tool on: the edges of the face or the edge under the pointer are projected.
  pub fn project_click(&mut self, host: &mut dyn ToolHost) -> bool {
    let Some(at) = self.pixel else {
      return false;
    };
    let Some(item) = host.pick_item(at, PickFilter::Smart) else {
      return true;
    };
    match host.projection_edges(&item, self.step) {
      Ok(edges) => {
        let step = self.step;
        let command = Command::new("Sketch: Project", move |document| {
          add_projected_edges(document, step, edges).map(|()| Some(step))
        });
        if let Err(message) = host.execute(command) {
          host.report_error(&message);
        }
      }
      Err(message) => host.report_error(&message),
    }
    self.project_pixel = None;
    true
  }

  /// Takes the projected curves of the model's newest result for this sketch, and the corners and edges of the bodies on
  /// screen in the plane (for snapping). Profiles are found again when the projected curves changed.
  pub fn sync_references(&mut self, host: &dyn ToolHost) {
    let output = host.model().and_then(|model| model.sketch_output(self.step).cloned());
    let same = match (&output, &self.output) {
      (Some(new), Some(old)) => Arc::ptr_eq(new, old),
      (None, None) => true,
      _ => false,
    };
    if !same {
      self.projections = output
        .as_ref()
        .map(|found| found.projections.clone())
        .unwrap_or_default();
      self
        .env
        .set_projected(self.projections.iter().map(|p| p.curves.clone()).collect());
      self.output = output;
      self.lit_projection = None;
      self.refresh_profiles();
    }
    let bodies = host.visible_geometry();
    let key = body_key(&bodies);
    if key != self.bodies_seen {
      self.env.body = body_lines(&self.frame, &bodies);
      self.bodies_seen = key;
    }
  }

  /// A click in select mode on a projected curve selects the projection (Delete removes it); false when none is near.
  pub fn select_projection(&mut self, p: crate::sketching::geom::Pt, document: &Document) -> bool {
    match nearest(&self.projections, p, self.tolerance) {
      Some(source) => {
        self.projection_key = projected_key(document, self.step, source);
        self.lit_projection = Some((source, true));
        self.selected.clear();
        self.touch_view();
        true
      }
      None => {
        if self.lit_projection.take().is_some() {
          self.touch_view();
        }
        false
      }
    }
  }

  /// Delete with a projection selected: the edge is taken out of the step (one undo step).
  pub fn delete_projection(&mut self, host: &mut dyn ToolHost) -> bool {
    let Some((source, true)) = self.lit_projection else {
      return false;
    };
    let step = self.step;
    let key = self.projection_key.take().unwrap_or_default();
    let command = Command::new("Sketch: Remove projection", move |document| {
      remove_projected_edge(document, step, source, &key).map(|()| Some(step))
    });
    self.lit_projection = None;
    if let Err(message) = host.execute(command) {
      host.report_error(&message);
    }
    true
  }

  /// Hovering a projected curve lights it (when it is not selected).
  pub fn hover_projection(&mut self, p: crate::sketching::geom::Pt) {
    if matches!(self.lit_projection, Some((_, true))) {
      return;
    }
    let hover = nearest(&self.projections, p, self.tolerance).map(|source| (source, false));
    if hover != self.lit_projection {
      self.lit_projection = hover;
      self.touch_view();
    }
  }
}
