//! `AppHost`: the `ToolHost` of the running application. It executes commands on the session, shows toasts, the hint
//! line, the form in the properties panel and the preview model in the viewport.

use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use daidalos_model::document::{BodyId, Document, EdgeRef, FaceRef, StepId};
use daidalos_model::rebuild::Model;

use super::command::Command;
use super::failure::FailureWatcher;
use super::overlay::SketchFrame;
use super::tool::{SnapPoint, ToolHost};
use crate::forms::preview::{EnginePreview, PreviewBackend};
use crate::forms::session::FormSession;
use crate::forms::widgets::FormPanel;
use crate::properties::PropertiesPanel;
use crate::session::Session;
use crate::viewport::controls::ViewportMode;
use crate::viewport::geometry::BodyGeometry;
use crate::viewport::selection::{PickFilter, SelectionItem};
use crate::viewport::widget::{ItemReference, Viewport};

/// Whether the desktop wants animations (GTK's `gtk-enable-animations`); without them the camera jumps.
fn animations() -> bool {
  gtk::Settings::default().is_none_or(|settings| settings.is_gtk_enable_animations())
}

pub struct AppHost {
  pub session: Rc<Session>,
  pub viewport: Rc<Viewport>,
  pub properties: Rc<PropertiesPanel>,
  /// Opened when a form is shown, so the panel is visible.
  pub properties_split: adw::OverlaySplitView,
  pub toasts: adw::ToastOverlay,
  pub hint: gtk::Label,
  pub watcher: Rc<FailureWatcher>,
  /// Whether this host pushed a pick filter that is still active (see `Viewport::push_pick_filter`).
  filter_pushed: bool,
  panel: Option<Rc<FormPanel>>,
}

impl AppHost {
  pub fn new(
    session: &Rc<Session>,
    viewport: &Rc<Viewport>,
    properties: &Rc<PropertiesPanel>,
    properties_split: &adw::OverlaySplitView,
    toasts: &adw::ToastOverlay,
    hint: &gtk::Label,
    watcher: &Rc<FailureWatcher>,
  ) -> Self {
    Self {
      session: Rc::clone(session),
      viewport: Rc::clone(viewport),
      properties: Rc::clone(properties),
      properties_split: properties_split.clone(),
      toasts: toasts.clone(),
      hint: hint.clone(),
      watcher: Rc::clone(watcher),
      filter_pushed: false,
      panel: None,
    }
  }

  /// The form panel that is open (for the smoke run).
  pub fn panel(&self) -> Option<Rc<FormPanel>> {
    self.panel.clone()
  }

  fn toast(&self, message: &str) {
    let toast = adw::Toast::new(message);
    toast.set_timeout(6);
    crate::toasts::show(&self.toasts, toast);
  }
}

impl ToolHost for AppHost {
  fn document(&self) -> Arc<Document> {
    self.session.document()
  }

  fn execute(&mut self, command: Command) -> Result<Option<StepId>, String> {
    let label = command.label().to_string();
    let before = self.session.model();
    let made = command
      .execute(&self.session)
      .map_err(|error| format!("{label} failed: {error}"))?;
    if let Some(step) = made {
      self.watcher.watch(step, before.as_ref());
    }
    Ok(made)
  }

  fn report_error(&mut self, message: &str) {
    self.toast(message);
  }

  fn set_hint(&mut self, text: &str) {
    self.hint.set_text(text);
    self.hint.set_visible(!text.is_empty());
  }

  fn set_viewport_mode(&mut self, mode: ViewportMode) {
    self.viewport.set_mode(mode);
  }

  fn set_pick_filter(&mut self, filter: Option<PickFilter>) {
    match filter {
      Some(filter) => {
        if self.filter_pushed {
          self.viewport.pop_pick_filter();
        }
        self.viewport.push_pick_filter(filter);
        self.filter_pushed = true;
      }
      None => {
        if std::mem::take(&mut self.filter_pushed) {
          self.viewport.pop_pick_filter();
        }
      }
    }
  }

  fn present_form(&mut self, form: Rc<FormSession>) {
    let panel = FormPanel::new(&form, &self.viewport);
    self.properties.show_form(&panel.widget);
    panel.focus_first_entry();
    self.properties_split.set_show_sidebar(true);
    self.panel = Some(panel);
  }

  fn close_form(&mut self) {
    if let Some(panel) = self.panel.take() {
      panel.dispose();
    }
    self.viewport.set_previewing(false);
    self.properties.close_form();
  }

  fn show_preview(&mut self, model: Option<Arc<Model>>) {
    self.viewport.set_previewing(model.is_some());
    match model.or_else(|| self.session.model()) {
      Some(model) => self.viewport.show_model(model),
      None => self.viewport.queue_render(),
    }
  }

  fn preview_backend(&self) -> Rc<dyn PreviewBackend> {
    // A fork shares the session engine's cache entries, so the first preview runs only the steps from the edited one on.
    Rc::new(EnginePreview::new(self.session.fork_engine()))
  }

  /// A corner the pointer is on (the hovered vertex of a body). More snap sources (edge ends, midpoints, sketch points)
  /// come with the sketch tools.
  fn snap(&self, _at: glam::Vec2) -> Option<SnapPoint> {
    let SelectionItem::Vertex { body, index } = self.viewport.selection().hover()? else {
      return None;
    };
    let point = *self.viewport.geometry(body)?.points.get(index as usize)?;
    Some(SnapPoint {
      world: glam::Vec3::from(point),
      kind: "vertex",
    })
  }

  fn project(&self, point: glam::Vec3) -> Option<glam::Vec2> {
    self.viewport.project(point)
  }

  fn pixel_size(&self) -> f32 {
    self.viewport.camera().pixel_size()
  }

  fn model(&self) -> Option<Arc<Model>> {
    self.session.model()
  }

  fn selection(&self) -> Vec<SelectionItem> {
    self.viewport.selection().items()
  }

  fn set_selection(&mut self, items: Vec<SelectionItem>) {
    self.viewport.selection().set(items);
  }

  fn face_reference(&self, body: BodyId, index: u32) -> Result<FaceRef, String> {
    match self.viewport.reference_for(&SelectionItem::Face { body, index })? {
      ItemReference::Face(face) => Ok(face),
      _ => Err("that is not a face".to_string()),
    }
  }

  fn set_origin_planes(&mut self, shown: bool) {
    self.viewport.set_origin_planes(shown);
  }

  fn look_at_plane(&mut self, frame: &SketchFrame) {
    self.viewport.look_at_frame(frame, true);
  }

  fn enter_sketch_view(&mut self, frame: &SketchFrame) {
    self.viewport.enter_sketch_view(frame, animations());
  }

  fn leave_sketch_view(&mut self) {
    self.viewport.leave_sketch_view(animations());
  }

  fn set_plane_choice(&mut self, on: bool) {
    self.viewport.set_plane_choice(on);
  }

  fn hover_name(&self) -> Option<String> {
    self.viewport.plane_choice_name(&self.session.document())
  }

  fn visible_bounds(&self, frame: &SketchFrame) -> Option<(f64, f64, f64, f64)> {
    let camera = self.viewport.camera();
    let (width, height) = self.viewport.area_size();
    let corners = [(0, 0), (width, 0), (width, height), (0, height)]
      .map(|(x, y)| camera.ray(glam::Vec2::new(x as f32, y as f32)))
      .map(|ray| frame.intersect(ray.origin, ray.direction));
    let hits: Vec<(f64, f64)> = corners.into_iter().flatten().collect();
    if hits.len() < 4 {
      return None;
    }
    let fold =
      |pick: fn(&(f64, f64)) -> f64, op: fn(f64, f64) -> f64, start: f64| hits.iter().map(pick).fold(start, op);
    Some((
      fold(|p| p.0, f64::min, f64::INFINITY),
      fold(|p| p.1, f64::min, f64::INFINITY),
      fold(|p| p.0, f64::max, f64::NEG_INFINITY),
      fold(|p| p.1, f64::max, f64::NEG_INFINITY),
    ))
  }

  fn visible_geometry(&self) -> Vec<(BodyId, Arc<BodyGeometry>)> {
    self
      .viewport
      .visible_bodies()
      .into_iter()
      .filter_map(|body| Some((body, self.viewport.geometry(body)?)))
      .collect()
  }

  fn pick_item(&self, at: glam::Vec2, filter: PickFilter) -> Option<SelectionItem> {
    self.viewport.item_with_filter(at, filter)
  }

  fn projection_edges(&self, item: &SelectionItem, sketch: StepId) -> Result<Vec<EdgeRef>, String> {
    let model = self.session.model().ok_or("The model is not built yet.")?;
    let earlier = model
      .step_before(sketch)
      .ok_or("There is nothing before the sketch to project.")?;
    let picks = match *item {
      SelectionItem::Edge { .. } => vec![*item],
      SelectionItem::Face { body, index } => model
        .face_edges(body, index as usize)
        .ok_or("That face is not part of the model.")?
        .into_iter()
        .map(|edge| SelectionItem::Edge {
          body,
          index: edge as u32,
        })
        .collect(),
      _ => {
        return Err(
          "Pick an edge or a face of a body to project (a corner cannot be projected on its own).".to_string(),
        );
      }
    };
    picks
      .iter()
      .map(|pick| self.edge_of(pick).map(|edge| EdgeRef { step: earlier, ..edge }))
      .collect()
  }
}

impl AppHost {
  /// The reference of an edge on screen (it fails when the pick is stale).
  fn edge_of(&self, item: &SelectionItem) -> Result<EdgeRef, String> {
    match self.viewport.reference_for(item)? {
      ItemReference::Edge(edge) => Ok(edge),
      _ => Err("That is not an edge.".to_string()),
    }
  }
}
