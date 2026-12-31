//! The tool framework (pure, no GTK): the `Tool` trait with a state machine per tool, the `ToolHost` a tool talks to,
//! and the `ToolController` that keeps exactly one tool active, routes events to it, makes Escape cancel and Enter
//! confirm, and cleans up when a tool ends.
//!
//! A tool never touches the session directly: it asks the host for the document, shows its UI through the host, and
//! changes the document by handing the host a `Command`.

use std::rc::Rc;
use std::sync::Arc;

use daidalos_model::document::{BodyId, Document, EdgeRef, FaceRef, StepId};
use daidalos_model::rebuild::Model;

use super::command::Command;
use super::event::{ToolEvent, ToolKey};
use super::overlay::{OverlayItem, SketchFrame};
use crate::forms::preview::PreviewBackend;
use crate::forms::session::FormSession;
use crate::viewport::controls::ViewportMode;
use crate::viewport::geometry::BodyGeometry;
use crate::viewport::selection::{PickFilter, SelectionItem};

/// Where a tool is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolState {
  /// Made, not started.
  Idle,
  /// Started and waiting for input.
  Active,
  /// Showing a result that is not committed yet.
  Previewing,
  /// Its command was executed: the tool is over.
  Committed,
  /// Cancelled without a change: the tool is over.
  Cancelled,
}

impl ToolState {
  /// Whether the tool is over.
  pub fn is_over(self) -> bool {
    matches!(self, Self::Committed | Self::Cancelled)
  }
}

/// A point the pointer snaps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapPoint {
  pub world: glam::Vec3,
  /// What it is (`vertex`), for the marker's tooltip and the hint.
  pub kind: &'static str,
}

/// How a palette button behaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
  /// Pressed and done (a plane to sketch on, Look At).
  Plain,
  /// Stays down while on (a drawing tool, Grid, Construction).
  Toggle(bool),
}

/// One button of the palette bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteButton {
  /// What the tool is told (`ToolEvent::Action`) when it is pressed.
  pub action: String,
  /// The text of a button that has no icon.
  pub label: String,
  /// The tooltip, with the shortcut.
  pub tip: String,
  /// A symbolic icon name; without one the label is shown.
  pub icon: Option<String>,
  pub kind: ButtonKind,
}

/// What the palette bar over the viewport shows for a tool that has one (the sketch tools): groups of buttons, and the
/// button that ends the tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
  pub groups: Vec<Vec<PaletteButton>>,
  /// Groups that open a popover from one button (the constraint tools): they would make the column too tall.
  pub popovers: Vec<PopoverGroup>,
  /// The label of the button that ends the tool ("Finish Sketch"); its action is `finish`.
  pub finish: Option<String>,
}

/// A button that opens a popover with more buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PopoverGroup {
  /// The icon of the button that opens it (`daidalos-sketch-<icon>-symbolic`).
  pub icon: String,
  pub tip: String,
  pub buttons: Vec<PaletteButton>,
  /// How many buttons are in a row of the popover.
  pub columns: u32,
  /// The popover stays open after a button (toggles that are set together, like the snap sources).
  pub keep_open: bool,
}

impl Palette {
  /// Every button, the ones in popovers too.
  pub fn buttons(&self) -> impl Iterator<Item = &PaletteButton> {
    self
      .groups
      .iter()
      .flatten()
      .chain(self.popovers.iter().flat_map(|popover| popover.buttons.iter()))
  }

  /// Whether the toggle with this action is on.
  #[cfg(test)]
  pub fn is_on(&self, action: &str) -> bool {
    self
      .buttons()
      .any(|button| button.action == action && button.kind == ButtonKind::Toggle(true))
  }

  /// The drawing tool that is down (the toggles that are no options).
  #[cfg(test)]
  pub fn active(&self) -> Option<String> {
    self
      .buttons()
      .find(|button| {
        button.kind == ButtonKind::Toggle(true)
          && !matches!(button.action.as_str(), "grid" | "construction" | "glyphs")
          && !button.action.starts_with("snap-")
      })
      .map(|button| button.action.clone())
  }
}

/// How the status line over the viewport is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
  Neutral,
  Good,
  Warning,
  Bad,
}

/// The status line of a tool (the constraint state of the sketch): a text, its tone, and whether a click on it does
/// something (`ToolEvent::Action("status")`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolStatus {
  pub text: String,
  pub tone: StatusTone,
  pub clickable: bool,
}

/// What a tool can ask of the application.
pub trait ToolHost {
  /// The document as it is now.
  fn document(&self) -> Arc<Document>;
  /// Executes a command on the session (one undo step). The error is the message for the user.
  fn execute(&mut self, command: Command) -> Result<Option<StepId>, String>;
  /// Tells the user something went wrong (a toast).
  fn report_error(&mut self, message: &str);
  /// The hint line at the bottom of the viewport; empty hides it.
  fn set_hint(&mut self, text: &str);
  fn set_viewport_mode(&mut self, mode: ViewportMode);
  /// Restricts what a click picks; `None` gives back the filter the user had.
  fn set_pick_filter(&mut self, filter: Option<PickFilter>);
  /// Shows a form in the properties panel.
  fn present_form(&mut self, form: Rc<FormSession>);
  fn close_form(&mut self);
  /// Shows a preview model instead of the real one; `None` shows the real model again.
  fn show_preview(&mut self, model: Option<Arc<Model>>);
  /// How preview rebuilds are made.
  fn preview_backend(&self) -> Rc<dyn PreviewBackend>;
  /// The point near the pointer (viewport pixels) that a drawing tool should snap to, if there is one.
  fn snap(&self, at: glam::Vec2) -> Option<SnapPoint>;
  /// Millimetres per pixel at the point the camera looks at (for snapping tolerances and the grid).
  fn pixel_size(&self) -> f32;
  /// The newest finished model, if there is one.
  fn model(&self) -> Option<Arc<Model>>;
  /// The viewport selection.
  fn selection(&self) -> Vec<SelectionItem>;
  /// Replaces the viewport selection (a sketch tool shows its selected entities there).
  fn set_selection(&mut self, items: Vec<SelectionItem>);
  /// The model reference of a face of a body on screen; fails with a readable message when the face is stale.
  fn face_reference(&self, body: BodyId, index: u32) -> Result<FaceRef, String>;
  /// Shows or hides the three origin plane quads that a click can choose (FR-18).
  fn set_origin_planes(&mut self, shown: bool);
  /// Turns the camera to look straight at a sketch plane (animated).
  fn look_at_plane(&mut self, frame: &SketchFrame);
  /// A sketch is entered (FR-28): holds the camera and turns it to look straight at the sketch plane. The only change of
  /// the camera that a tool makes by itself.
  fn enter_sketch_view(&mut self, frame: &SketchFrame);
  /// The sketch ended: the camera turns back to the one held when it started, unless the owner moved it meanwhile.
  fn leave_sketch_view(&mut self);
  /// Whether the pointer is chosing a sketch plane (FR-29): the origin planes and the planar faces under it light up.
  fn set_plane_choice(&mut self, on: bool);
  /// The name of the plane or planar face that is lit while a sketch plane is chosen ('XY plane', 'Face of Body 1').
  fn hover_name(&self) -> Option<String>;
  /// The pixel (logical, origin top left) a point in space is at in the current view; `None` behind the camera.
  fn project(&self, point: glam::Vec3) -> Option<glam::Vec2>;
  /// The part of a sketch plane the viewport shows, as (u min, v min, u max, v max); `None` when the camera does not see
  /// the plane (looking along it).
  fn visible_bounds(&self, frame: &SketchFrame) -> Option<(f64, f64, f64, f64)>;
  /// The geometry (corners and edge pieces) of the bodies on screen, for snapping to them in a sketch (T-37).
  fn visible_geometry(&self) -> Vec<(BodyId, Arc<BodyGeometry>)> {
    Vec::new()
  }
  /// The face, edge or corner of a body under a pixel, picked with `filter` whatever the viewport mode is (a sketch tool
  /// owns the left button but may still pick body geometry, T-37).
  fn pick_item(&self, _at: glam::Vec2, _filter: PickFilter) -> Option<SelectionItem> {
    None
  }
  /// The edges a pick stands for in a projection into the sketch step `sketch`: an edge itself, the edges around a face,
  /// referenced as of the step before the sketch; the message says why not (a corner, a body, a stale pick).
  fn projection_edges(&self, _item: &SelectionItem, _sketch: StepId) -> Result<Vec<EdgeRef>, String> {
    Err("Nothing can be projected here.".to_string())
  }
}

/// A tool: a state machine that reacts to events and the clock and changes the document through commands.
pub trait Tool {
  fn id(&self) -> &'static str;
  fn state(&self) -> ToolState;
  /// What to do next, for the hint line.
  fn hint(&self) -> String;
  /// What the left button does while the tool is active.
  fn mode(&self) -> ViewportMode {
    ViewportMode::Tool
  }
  /// The selection filter the tool wants.
  fn pick_filter(&self) -> Option<PickFilter> {
    None
  }
  /// Whether the three origin plane quads are shown for a click that chooses a plane (a new sketch waiting for its
  /// plane, FR-18).
  fn origin_planes(&self) -> bool {
    false
  }
  /// Whether the tool waits for the owner to choose the plane of a new sketch: the viewport then lights up the origin
  /// plane or planar face under the pointer (FR-29).
  fn plane_choice(&self) -> bool {
    false
  }
  /// The pointer shape, a CSS cursor name.
  fn cursor(&self) -> &'static str {
    "default"
  }
  /// What the tool draws over the viewport.
  fn overlay(&self) -> Vec<OverlayItem> {
    Vec::new()
  }
  /// The sketch plane pointer events are also given in.
  fn sketch_frame(&self) -> Option<SketchFrame> {
    None
  }
  /// The buttons the palette bar shows for the tool (`None`: no bar).
  fn palette(&self) -> Option<Palette> {
    None
  }
  /// What the tool draws that changes rarely (the curves and profiles of the sketch being edited): shared, so that
  /// nothing is copied while the pointer moves. `overlay` has what changes with every event.
  fn backdrop(&self) -> Rc<Vec<OverlayItem>> {
    Rc::default()
  }
  #[cfg(test)]
  fn backdrop_builds(&self) -> u32 {
    0
  }
  /// How many dimension layouts were computed (the shapes are cached per state of the sketch).
  #[cfg(test)]
  fn layout_builds(&self) -> u32 {
    0
  }
  /// A status line shown at the top of the viewport (`None`: none).
  fn status(&self) -> Option<ToolStatus> {
    None
  }
  /// The sketch step the tool edits: its curves are drawn by the tool, not by the layer of finished sketches.
  fn active_sketch(&self) -> Option<StepId> {
    None
  }
  fn activate(&mut self, host: &mut dyn ToolHost);
  /// Handles an event; false when the tool has no use for it (the controller then applies Escape and Enter).
  fn event(&mut self, event: &ToolEvent, host: &mut dyn ToolHost) -> bool;
  /// The clock: `now` in milliseconds (debounce of previews).
  fn tick(&mut self, now: u64, host: &mut dyn ToolHost);
  /// Enter: commit what the tool has.
  fn confirm(&mut self, host: &mut dyn ToolHost);
  /// Ends the tool without a change and cleans up (also when another tool is chosen).
  fn cancel(&mut self, host: &mut dyn ToolHost);
  /// The tool is over, whichever way it ended (Finish, Escape, another tool, an undo that removed its step): the last
  /// call, to give back what the tool took from the host.
  fn finished(&mut self, _host: &mut dyn ToolHost) {}
}

/// What the controller has set on the host for the tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Applied {
  mode: ViewportMode,
  filter: Option<PickFilter>,
  planes: bool,
  choice: bool,
}

/// Keeps one tool active.
#[derive(Default)]
pub struct ToolController {
  tool: Option<Box<dyn Tool>>,
  applied: Option<Applied>,
  hint: String,
  last_end: Option<(&'static str, ToolState)>,
}

impl ToolController {
  pub fn new() -> Self {
    Self::default()
  }

  pub fn active_id(&self) -> Option<&'static str> {
    self.tool.as_ref().map(|tool| tool.id())
  }

  #[cfg(test)]
  pub fn state(&self) -> Option<ToolState> {
    self.tool.as_ref().map(|tool| tool.state())
  }

  /// How the last tool ended.
  pub fn last_end(&self) -> Option<(&'static str, ToolState)> {
    self.last_end
  }

  pub fn overlay(&self) -> Vec<OverlayItem> {
    self.tool.as_ref().map(|tool| tool.overlay()).unwrap_or_default()
  }

  pub fn cursor(&self) -> &'static str {
    self.tool.as_ref().map_or("default", |tool| tool.cursor())
  }

  pub fn sketch_frame(&self) -> Option<SketchFrame> {
    self.tool.as_ref().and_then(|tool| tool.sketch_frame())
  }

  /// How often the tool built its static layer (for the tests of the cache).
  #[cfg(test)]
  pub fn backdrop_builds(&self) -> u32 {
    self.tool.as_ref().map_or(0, |tool| tool.backdrop_builds())
  }

  #[cfg(test)]
  pub fn layout_builds(&self) -> u32 {
    self.tool.as_ref().map_or(0, |tool| tool.layout_builds())
  }

  pub fn backdrop(&self) -> Rc<Vec<OverlayItem>> {
    self.tool.as_ref().map(|tool| tool.backdrop()).unwrap_or_default()
  }

  pub fn palette(&self) -> Option<Palette> {
    self.tool.as_ref().and_then(|tool| tool.palette())
  }

  pub fn active_sketch(&self) -> Option<StepId> {
    self.tool.as_ref().and_then(|tool| tool.active_sketch())
  }

  pub fn status(&self) -> Option<ToolStatus> {
    self.tool.as_ref().and_then(|tool| tool.status())
  }

  /// Starts `tool`; a tool that is active is asked to cancel first.
  pub fn start(&mut self, mut tool: Box<dyn Tool>, host: &mut dyn ToolHost) {
    self.cancel(host);
    tool.activate(host);
    self.tool = Some(tool);
    self.last_end = None;
    self.sync(host);
  }

  /// Cancels the active tool, if any.
  pub fn cancel(&mut self, host: &mut dyn ToolHost) {
    if let Some(tool) = self.tool.as_mut() {
      tool.cancel(host);
    }
    self.sync(host);
  }

  /// Routes an event: to the tool first, then Escape cancels and Enter confirms what it did not take. Returns whether
  /// the event was used (by the tool, or as Escape or Enter), so the caller can keep it from other handlers.
  pub fn event(&mut self, event: &ToolEvent, host: &mut dyn ToolHost) -> bool {
    let Some(tool) = self.tool.as_mut() else {
      return false;
    };
    let mut used = tool.event(event, host);
    if !used {
      used = match event {
        ToolEvent::Key {
          key: ToolKey::Escape, ..
        } => {
          tool.cancel(host);
          true
        }
        ToolEvent::Key {
          key: ToolKey::Enter, ..
        } => {
          tool.confirm(host);
          true
        }
        _ => false,
      };
    }
    self.sync(host);
    used
  }

  pub fn tick(&mut self, now: u64, host: &mut dyn ToolHost) {
    if let Some(tool) = self.tool.as_mut() {
      tool.tick(now, host);
    }
    self.sync(host);
  }

  /// Brings the host in line with the tool: viewport mode, filter, hint; ends a tool that is over.
  fn sync(&mut self, host: &mut dyn ToolHost) {
    if self.tool.as_ref().is_some_and(|tool| tool.state().is_over()) {
      self.finish(host);
      return;
    }
    let Some(tool) = self.tool.as_ref() else {
      return;
    };
    let wanted = Applied {
      mode: tool.mode(),
      filter: tool.pick_filter(),
      planes: tool.origin_planes(),
      choice: tool.plane_choice(),
    };
    if self.applied != Some(wanted) {
      host.set_viewport_mode(wanted.mode);
      host.set_origin_planes(wanted.planes);
      host.set_plane_choice(wanted.choice);
      if self.applied.map(|applied| applied.filter) != Some(wanted.filter) {
        host.set_pick_filter(wanted.filter);
      }
      self.applied = Some(wanted);
    }
    let hint = tool.hint();
    if hint != self.hint {
      host.set_hint(&hint);
      self.hint = hint;
    }
  }

  fn finish(&mut self, host: &mut dyn ToolHost) {
    if let Some(mut tool) = self.tool.take() {
      self.last_end = Some((tool.id(), tool.state()));
      tool.finished(host);
    }
    host.set_plane_choice(false);
    host.set_viewport_mode(ViewportMode::Select);
    host.set_pick_filter(None);
    host.set_origin_planes(false);
    host.set_hint("");
    self.applied = None;
    self.hint.clear();
  }
}

#[cfg(test)]
pub mod fake {
  //! A host that records what the tools ask for, for the tests of the tools and the controller.

  use super::*;
  use crate::forms::preview::{PreviewJob, PreviewResult};

  /// A backend whose jobs finish when the test says so.
  #[derive(Default)]
  pub struct FakeBackend {
    pub started: std::cell::RefCell<Vec<Rc<std::cell::Cell<FakeJobState>>>>,
  }

  #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
  pub enum FakeJobState {
    #[default]
    Running,
    Finished,
    Cancelled,
  }

  struct FakeJob(Rc<std::cell::Cell<FakeJobState>>);

  impl PreviewJob for FakeJob {
    fn poll(&mut self) -> Option<PreviewResult> {
      (self.0.get() == FakeJobState::Finished).then_some(PreviewResult {
        model: None,
        error: None,
      })
    }

    fn cancel(&mut self) {
      self.0.set(FakeJobState::Cancelled);
    }
  }

  impl PreviewBackend for FakeBackend {
    fn start(&self, _: Arc<Document>, _: StepId) -> Box<dyn PreviewJob> {
      let state = Rc::new(std::cell::Cell::new(FakeJobState::Running));
      self.started.borrow_mut().push(Rc::clone(&state));
      Box::new(FakeJob(state))
    }
  }

  pub struct FakeHost {
    pub document: Arc<Document>,
    /// When set, commands run on this session and `document()` reads from it.
    pub session: Option<Rc<crate::session::Session>>,
    pub backend: Rc<FakeBackend>,
    /// A real backend for the tests that need a preview model.
    pub backend_override: Option<Rc<dyn PreviewBackend>>,
    pub commands: Vec<String>,
    pub errors: Vec<String>,
    pub hints: Vec<String>,
    pub modes: Vec<ViewportMode>,
    pub filters: Vec<Option<PickFilter>>,
    pub form: Option<Rc<FormSession>>,
    pub shown: Vec<bool>,
    pub fail_commands: bool,
    pub selected: Vec<SelectionItem>,
    pub looked_at: Vec<SketchFrame>,
    /// Every `set_origin_planes` call.
    pub origin_planes: Vec<bool>,
    /// Every `enter_sketch_view` and `leave_sketch_view` call: the frame turned to, or `None` for the way back.
    pub sketch_views: Vec<Option<SketchFrame>>,
    /// Every `set_plane_choice` call.
    pub plane_choices: Vec<bool>,
    /// What `hover_name` says.
    pub hovered: Option<String>,
    /// Millimetres per pixel.
    pub pixel_size: f32,
    /// How points of space become pixels; by default x times 10 and y times -10 (the view of the XY plane, y up).
    pub projection: Option<fn(glam::Vec3) -> glam::Vec2>,
    /// The bodies the host shows (their corners and edges snap in a sketch).
    pub bodies: Vec<(BodyId, Arc<BodyGeometry>)>,
    /// What a pick at any pixel finds, and the edges a projection of it gives.
    pub pick: Option<SelectionItem>,
    pub projected_edges: Result<Vec<EdgeRef>, String>,
  }

  impl FakeHost {
    pub fn new(document: Document) -> Self {
      Self {
        document: Arc::new(document),
        session: None,
        backend: Rc::default(),
        backend_override: None,
        commands: Vec::new(),
        errors: Vec::new(),
        hints: Vec::new(),
        modes: Vec::new(),
        filters: Vec::new(),
        form: None,
        shown: Vec::new(),
        fail_commands: false,
        selected: Vec::new(),
        looked_at: Vec::new(),
        origin_planes: Vec::new(),
        sketch_views: Vec::new(),
        plane_choices: Vec::new(),
        hovered: None,
        pixel_size: 0.1,
        projection: None,
        bodies: Vec::new(),
        pick: None,
        projected_edges: Err("no projection".into()),
      }
    }
  }

  impl ToolHost for FakeHost {
    fn document(&self) -> Arc<Document> {
      self
        .session
        .as_ref()
        .map_or_else(|| Arc::clone(&self.document), |session| session.document())
    }

    fn execute(&mut self, command: Command) -> Result<Option<StepId>, String> {
      self.commands.push(command.label().to_string());
      if self.fail_commands {
        return Err("refused".into());
      }
      if let Some(session) = &self.session {
        return command.execute(session).map_err(|error| error.0);
      }
      let mut document = Document::clone(&self.document);
      let id = command.run_on(&mut document).map_err(|error| error.0)?;
      self.document = Arc::new(document);
      Ok(id)
    }

    fn report_error(&mut self, message: &str) {
      self.errors.push(message.to_string());
    }

    fn set_hint(&mut self, text: &str) {
      self.hints.push(text.to_string());
    }

    fn set_viewport_mode(&mut self, mode: ViewportMode) {
      self.modes.push(mode);
    }

    fn set_pick_filter(&mut self, filter: Option<PickFilter>) {
      self.filters.push(filter);
    }

    fn present_form(&mut self, form: Rc<FormSession>) {
      self.form = Some(form);
    }

    fn close_form(&mut self) {
      self.form = None;
    }

    fn show_preview(&mut self, model: Option<Arc<Model>>) {
      self.shown.push(model.is_some());
    }

    fn snap(&self, _: glam::Vec2) -> Option<SnapPoint> {
      None
    }

    fn project(&self, point: glam::Vec3) -> Option<glam::Vec2> {
      Some(self.projection.map_or_else(
        || glam::Vec2::new(point.x * 10.0, -point.y * 10.0),
        |project| project(point),
      ))
    }

    fn pixel_size(&self) -> f32 {
      self.pixel_size
    }

    fn model(&self) -> Option<Arc<Model>> {
      self.session.as_ref().and_then(|session| session.model())
    }

    fn selection(&self) -> Vec<SelectionItem> {
      self.selected.clone()
    }

    fn set_selection(&mut self, items: Vec<SelectionItem>) {
      self.selected = items;
    }

    fn face_reference(&self, body: BodyId, index: u32) -> Result<FaceRef, String> {
      let model = self.model().ok_or("no model")?;
      model
        .face_ref_for(body, index as usize)
        .map_err(|error| error.to_string())
    }

    fn set_origin_planes(&mut self, shown: bool) {
      self.origin_planes.push(shown);
    }

    fn look_at_plane(&mut self, frame: &SketchFrame) {
      self.looked_at.push(*frame);
    }

    fn enter_sketch_view(&mut self, frame: &SketchFrame) {
      self.sketch_views.push(Some(*frame));
    }

    fn leave_sketch_view(&mut self) {
      self.sketch_views.push(None);
    }

    fn set_plane_choice(&mut self, on: bool) {
      self.plane_choices.push(on);
    }

    fn hover_name(&self) -> Option<String> {
      self.hovered.clone()
    }

    fn visible_bounds(&self, _: &SketchFrame) -> Option<(f64, f64, f64, f64)> {
      Some((-100.0, -100.0, 100.0, 100.0))
    }

    fn visible_geometry(&self) -> Vec<(BodyId, Arc<BodyGeometry>)> {
      self.bodies.clone()
    }

    fn pick_item(&self, _: glam::Vec2, _: PickFilter) -> Option<SelectionItem> {
      self.pick
    }

    fn projection_edges(&self, _: &SelectionItem, _: StepId) -> Result<Vec<EdgeRef>, String> {
      self.projected_edges.clone()
    }

    fn preview_backend(&self) -> Rc<dyn PreviewBackend> {
      self
        .backend_override
        .clone()
        .unwrap_or_else(|| Rc::clone(&self.backend) as Rc<dyn PreviewBackend>)
    }
  }
}

#[cfg(test)]
mod tests {
  use super::fake::FakeHost;
  use super::*;
  use crate::tools::event::{Modifiers, PointerPhase};
  use glam::Vec2;

  /// A tool with two clicks: the first starts, the second commits. Escape in the middle steps back before it cancels.
  struct TwoClicks {
    state: ToolState,
    first: Option<Vec2>,
    log: Rc<std::cell::RefCell<Vec<&'static str>>>,
  }

  impl TwoClicks {
    fn new(log: &Rc<std::cell::RefCell<Vec<&'static str>>>) -> Box<Self> {
      Box::new(Self {
        state: ToolState::Idle,
        first: None,
        log: Rc::clone(log),
      })
    }
  }

  impl Tool for TwoClicks {
    fn id(&self) -> &'static str {
      "two-clicks"
    }

    fn state(&self) -> ToolState {
      self.state
    }

    fn hint(&self) -> String {
      if self.first.is_some() {
        "Pick the end".into()
      } else {
        "Pick the start".into()
      }
    }

    fn pick_filter(&self) -> Option<PickFilter> {
      Some(PickFilter::Faces)
    }

    fn activate(&mut self, _: &mut dyn ToolHost) {
      self.state = ToolState::Active;
      self.log.borrow_mut().push("activate");
    }

    fn event(&mut self, event: &ToolEvent, host: &mut dyn ToolHost) -> bool {
      match event {
        ToolEvent::Pointer {
          phase: PointerPhase::Press,
          at,
          ..
        } => {
          self.click(*at, host);
          true
        }
        ToolEvent::Key {
          key: ToolKey::Escape, ..
        } if self.first.take().is_some() => {
          self.state = ToolState::Active;
          true
        }
        _ => false,
      }
    }

    fn tick(&mut self, _: u64, _: &mut dyn ToolHost) {}

    fn confirm(&mut self, _: &mut dyn ToolHost) {
      self.log.borrow_mut().push("confirm");
    }

    fn cancel(&mut self, _: &mut dyn ToolHost) {
      self.state = ToolState::Cancelled;
      self.log.borrow_mut().push("cancel");
    }
  }

  impl TwoClicks {
    fn click(&mut self, at: Vec2, host: &mut dyn ToolHost) {
      match self.first {
        None => {
          self.first = Some(at);
          self.state = ToolState::Previewing;
        }
        Some(_) => {
          let result = host.execute(Command::new("Two clicks", |_| Ok(None)));
          match result {
            Ok(_) => self.state = ToolState::Committed,
            Err(message) => host.report_error(&message),
          }
        }
      }
    }
  }

  fn press(x: f32) -> ToolEvent {
    ToolEvent::Pointer {
      phase: PointerPhase::Press,
      button: 1,
      clicks: 1,
      at: Vec2::new(x, 0.0),
      sketch: None,
      dragged: false,
      modifiers: Modifiers::default(),
    }
  }

  fn key(key: ToolKey) -> ToolEvent {
    ToolEvent::Key {
      key,
      modifiers: Modifiers::default(),
    }
  }

  fn setup() -> (ToolController, FakeHost, Rc<std::cell::RefCell<Vec<&'static str>>>) {
    let log = Rc::default();
    (ToolController::new(), FakeHost::new(Document::new()), log)
  }

  #[test]
  fn starting_a_tool_takes_the_left_button_sets_the_filter_and_shows_the_hint() {
    let (mut controller, mut host, log) = setup();
    controller.start(TwoClicks::new(&log), &mut host);
    assert_eq!(controller.active_id(), Some("two-clicks"));
    assert_eq!(controller.state(), Some(ToolState::Active));
    assert_eq!(host.modes, vec![ViewportMode::Tool]);
    assert_eq!(host.filters, vec![Some(PickFilter::Faces)]);
    assert_eq!(host.hints, vec!["Pick the start"]);
    assert_eq!(controller.cursor(), "default");
  }

  #[test]
  fn the_state_machine_follows_the_clicks_and_ends_with_a_commit() {
    let (mut controller, mut host, log) = setup();
    controller.start(TwoClicks::new(&log), &mut host);
    controller.event(&press(1.0), &mut host);
    assert_eq!(controller.state(), Some(ToolState::Previewing));
    assert_eq!(host.hints.last().map(String::as_str), Some("Pick the end"));
    controller.event(&press(2.0), &mut host);
    assert_eq!(controller.active_id(), None);
    assert_eq!(controller.last_end(), Some(("two-clicks", ToolState::Committed)));
    assert_eq!(host.commands, vec!["Two clicks"]);
    assert_eq!(host.modes.last(), Some(&ViewportMode::Select));
    assert_eq!(host.filters.last(), Some(&None));
    assert_eq!(host.hints.last().map(String::as_str), Some(""));
  }

  #[test]
  fn escape_goes_to_the_tool_first_and_cancels_when_it_has_no_use_for_it() {
    let (mut controller, mut host, log) = setup();
    controller.start(TwoClicks::new(&log), &mut host);
    controller.event(&press(1.0), &mut host);
    controller.event(&key(ToolKey::Escape), &mut host);
    assert_eq!(
      controller.state(),
      Some(ToolState::Active),
      "the first Escape steps back"
    );
    controller.event(&key(ToolKey::Escape), &mut host);
    assert_eq!(controller.last_end(), Some(("two-clicks", ToolState::Cancelled)));
    assert!(host.commands.is_empty());
  }

  #[test]
  fn enter_confirms_what_the_tool_did_not_take() {
    let (mut controller, mut host, log) = setup();
    controller.start(TwoClicks::new(&log), &mut host);
    controller.event(&key(ToolKey::Enter), &mut host);
    assert_eq!(log.borrow().as_slice(), ["activate", "confirm"]);
  }

  #[test]
  fn only_one_tool_is_active_and_switching_cancels_the_old_one_cleanly() {
    let (mut controller, mut host, log) = setup();
    controller.start(TwoClicks::new(&log), &mut host);
    controller.event(&press(1.0), &mut host);
    controller.start(TwoClicks::new(&log), &mut host);
    assert_eq!(log.borrow().as_slice(), ["activate", "cancel", "activate"]);
    assert_eq!(controller.state(), Some(ToolState::Active));
    assert_eq!(host.hints.last().map(String::as_str), Some("Pick the start"));
    assert!(host.commands.is_empty());
  }

  #[test]
  fn a_failing_command_reports_the_error_and_the_tool_stays_active() {
    let (mut controller, mut host, log) = setup();
    host.fail_commands = true;
    controller.start(TwoClicks::new(&log), &mut host);
    controller.event(&press(1.0), &mut host);
    controller.event(&press(2.0), &mut host);
    assert_eq!(host.errors, vec!["refused"]);
    assert_eq!(controller.state(), Some(ToolState::Previewing));
  }

  #[test]
  fn events_without_a_tool_are_ignored() {
    let (mut controller, mut host, _) = setup();
    controller.event(&key(ToolKey::Escape), &mut host);
    controller.tick(10, &mut host);
    controller.cancel(&mut host);
    assert_eq!(controller.active_id(), None);
    assert!(host.modes.is_empty());
  }
}
