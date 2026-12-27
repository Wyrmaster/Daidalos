//! The sketch tool: "New Sketch" (choose a plane, then edit) and "Edit Sketch". While a sketch is edited the tool owns
//! the left button (`ViewportMode::Tool`), shows the plane's grid and the sketch, dims the model, and runs the
//! drawing tools. Every completed piece is stored as one undo step; Finish Sketch, Enter or Escape with nothing
//! left to step back from ends the tool.

use std::rc::Rc;

use daidalos_kernel::Plane;
use daidalos_model::document::{OriginPlane, PlaneRef, StepId, StepKind};
use daidalos_model::rebuild::StepStatus;

use super::commit::{add_sketch, load};
use super::draw::{Input, buttons};
use super::work::Work;
use crate::tools::command::Command;
use crate::tools::event::{PointerPhase, ToolEvent, ToolKey};
use crate::tools::overlay::{OverlayItem, SketchFrame};
use crate::tools::tool::{ButtonKind, Palette, PaletteButton, Tool, ToolHost, ToolState};
use crate::viewport::controls::ViewportMode;
use crate::viewport::selection::{PickFilter, SelectionItem};

pub const ID: &str = "sketch";

/// What the tool does when it starts.
#[derive(Clone, Debug)]
enum Start {
  /// Ask for the plane.
  Pick,
  /// A new sketch on this plane (and the plane's geometry when it is already known, as for a face).
  Plane(PlaneRef, Option<Plane>),
  /// An existing sketch.
  Edit(StepId),
}

pub struct SketchTool {
  state: ToolState,
  start: Start,
  work: Option<Work>,
  /// What changes with the pointer, and the shared curves and profiles (see `Work::backdrop`).
  overlay: Vec<OverlayItem>,
  backdrop: Rc<Vec<OverlayItem>>,
  /// The construction planes that can be chosen: step and name.
  planes: Vec<(u64, String)>,
}

/// How the drawing tools are grouped in the bar.
const TOOL_GROUPS: [usize; 5] = [1, 2, 2, 2, 4];

/// The keys of the drawing tools.
const SHORTCUTS: [(char, &str); 8] = [
  ('l', "line"),
  ('r', "rectangle"),
  ('c', "circle"),
  ('a', "arc-3p"),
  ('e', "ellipse"),
  ('g', "polygon"),
  ('p', "point"),
  ('s', "spline"),
];

fn origin_plane(plane: OriginPlane) -> Plane {
  match plane {
    OriginPlane::Xy => Plane::XY,
    OriginPlane::Xz => Plane::XZ,
    OriginPlane::Yz => Plane::YZ,
  }
}

fn button(action: &str, label: &str, tip: &str) -> PaletteButton {
  PaletteButton {
    action: action.into(),
    label: label.into(),
    tip: tip.into(),
    icon: None,
    kind: ButtonKind::Plain,
  }
}

/// A button with an icon (`daidalos-sketch-<name>-symbolic`); a toggle when `on` says whether it is down.
fn icon_button(action: &str, tip: &str, on: Option<bool>) -> PaletteButton {
  PaletteButton {
    icon: Some(format!("daidalos-sketch-{action}-symbolic")),
    kind: on.map_or(ButtonKind::Plain, ButtonKind::Toggle),
    ..button(action, action, tip)
  }
}

/// The tip of a drawing tool with its key.
fn tool_tip(id: &str, tip: &str) -> String {
  match SHORTCUTS.iter().find(|(_, known)| *known == id) {
    Some((key, _)) => format!("{tip} ({})", key.to_ascii_uppercase()),
    None => tip.to_string(),
  }
}

impl SketchTool {
  fn with(start: Start) -> Box<Self> {
    Box::new(Self {
      state: ToolState::Idle,
      start,
      work: None,
      overlay: Vec::new(),
      backdrop: Rc::default(),
      planes: Vec::new(),
    })
  }

  /// "New Sketch": the plane comes from a selected planar face or from the plane buttons.
  pub fn create() -> Box<dyn Tool> {
    Self::with(Start::Pick)
  }

  /// A new sketch on a plane that is already known.
  pub fn on_plane(plane: PlaneRef) -> Box<dyn Tool> {
    Self::with(Start::Plane(plane, None))
  }

  /// "Edit Sketch".
  pub fn edit(step: StepId) -> Box<dyn Tool> {
    Self::with(Start::Edit(step))
  }

  fn fail(&mut self, host: &mut dyn ToolHost, message: &str) {
    host.report_error(message);
    self.state = ToolState::Cancelled;
  }

  // ----- starting -----

  fn frame_of(
    host: &dyn ToolHost,
    plane: &PlaneRef,
    step: Option<StepId>,
    known: Option<Plane>,
  ) -> Option<SketchFrame> {
    let plane = match (known, plane) {
      (Some(known), _) => known,
      (None, PlaneRef::Origin { plane }) => origin_plane(*plane),
      (None, PlaneRef::Construction { step }) => host.model()?.plane_of(*step)?,
      (None, PlaneRef::Face { .. }) => host.model()?.plane_of(step?)?,
    };
    Some(SketchFrame::from_plane(&plane))
  }

  fn begin_new(&mut self, host: &mut dyn ToolHost, plane: PlaneRef, known: Option<Plane>) {
    let Some(frame) = Self::frame_of(host, &plane, None, known) else {
      return self.fail(host, "That plane is not built yet.");
    };
    let made = plane.clone();
    let command = Command::new("New Sketch", move |document| add_sketch(document, made).map(Some));
    match host.execute(command) {
      Ok(Some(step)) => self.enter(host, step, frame),
      Ok(None) => self.fail(host, "The sketch was not made."),
      Err(message) => self.fail(host, &message),
    }
  }

  fn begin_edit(&mut self, host: &mut dyn ToolHost, step: StepId) {
    let document = host.document();
    let Some((_, plane)) = load(&document, step) else {
      return self.fail(host, "That sketch cannot be opened.");
    };
    match Self::frame_of(host, &plane, Some(step), None) {
      Some(frame) => self.enter(host, step, frame),
      None => {
        let message = Self::missing_plane(host, step);
        self.fail(host, &message);
      }
    }
  }

  /// Why the plane of a sketch cannot be had: its step failed in the rebuild (the face or plane it lies on is gone), or the
  /// model has not caught up with the document yet.
  fn missing_plane(host: &dyn ToolHost, step: StepId) -> String {
    let failed = host
      .model()
      .and_then(|model| model.report(step).map(|report| report.status.clone()));
    match failed {
      Some(StepStatus::Failed(reason)) => {
        format!("The sketch plane no longer exists ({reason}).")
      }
      Some(StepStatus::Suppressed) => "The sketch is suppressed; unsuppress it to edit it.".into(),
      _ => "The model is still being rebuilt; try again in a moment.".into(),
    }
  }

  fn enter(&mut self, host: &mut dyn ToolHost, step: StepId, frame: SketchFrame) {
    let document = host.document();
    let (Some((sketch, _)), Some(seen)) = (load(&document, step), document.step(step).cloned()) else {
      return self.fail(host, "That sketch cannot be opened.");
    };
    let mut work = Work::new(step, frame, sketch, seen);
    work.scale(f64::from(host.pixel_size()));
    host.set_selection(Vec::new());
    host.look_at_plane(&frame);
    self.work = Some(work);
    self.state = ToolState::Active;
    self.refresh_overlay(host);
  }

  fn refresh_overlay(&mut self, host: &dyn ToolHost) {
    let document = host.document();
    let bounds = self.work.as_ref().and_then(|work| host.visible_bounds(&work.frame));
    if let Some(work) = self.work.as_mut() {
      self.overlay = work.overlay(&document, bounds);
      self.backdrop = work.backdrop();
    }
  }

  /// A planar face of the selection becomes the plane.
  fn take_selected_face(&mut self, host: &mut dyn ToolHost) {
    let face = host.selection().into_iter().find_map(|item| match item {
      SelectionItem::Face { body, index } => Some((body, index)),
      _ => None,
    });
    let Some((body, index)) = face else {
      return;
    };
    let plane = host.model().and_then(|model| model.face_plane(body, index as usize));
    let reference = host.face_reference(body, index);
    match (plane, reference) {
      (Some(plane), Ok(face)) => self.begin_new(host, PlaneRef::Face { face }, Some(plane)),
      (None, _) => {
        host.report_error("A sketch needs a planar face.");
        host.set_selection(Vec::new());
      }
      (_, Err(message)) => {
        host.report_error(&message);
        host.set_selection(Vec::new());
      }
    }
  }

  // ----- events while editing -----

  fn pointer(&mut self, event: &ToolEvent, host: &mut dyn ToolHost) -> bool {
    let ToolEvent::Pointer {
      phase,
      button,
      clicks,
      at,
      sketch,
      dragged,
      modifiers,
    } = event
    else {
      return false;
    };
    let (Some(work), Some(p)) = (self.work.as_mut(), *sketch) else {
      return false;
    };
    work.raw = Some(p);
    work.pixel = Some(*at);
    work.no_inference = modifiers.alt;
    match (phase, button) {
      (PointerPhase::Move, _) => {
        if work.drawing.is_some() {
          work.drive(Input::Move(p), host);
        } else {
          work.hover = super::pick::nearest(&work.sketch, p, work.tolerance);
        }
        false
      }
      (PointerPhase::Press, 1) => Self::press(work, (p, *clicks, modifiers.ctrl), host),
      (PointerPhase::Release, 1) => {
        let finish_drag = std::mem::take(&mut work.armed) && *dragged;
        finish_drag && work.drive(Input::Click(p), host)
      }
      (PointerPhase::Release, 3) if !dragged => work.drive(Input::Finish, host),
      _ => false,
    }
  }

  fn press(work: &mut Work, (p, clicks, ctrl): (super::geom::Pt, u32, bool), host: &mut dyn ToolHost) -> bool {
    if work.drawing.is_none() {
      work.click_select(p, ctrl, host);
      return true;
    }
    if clicks >= 2 {
      return work.drive(Input::DoubleClick(p), host);
    }
    let was_busy = work.is_drawing_busy();
    let used = work.drive(Input::Click(p), host);
    work.armed = !was_busy && work.is_drawing_busy();
    used
  }

  fn key(&mut self, key: ToolKey, host: &mut dyn ToolHost) -> bool {
    let Some(work) = self.work.as_mut() else {
      return false;
    };
    match key {
      ToolKey::Escape => Self::escape(work, host),
      ToolKey::Enter => work.drive(Input::Accept, host),
      ToolKey::Delete => work.delete_selected(host),
      other => work.drive(Input::Key(other), host) || Self::shortcut(work, other),
    }
  }

  fn escape(work: &mut Work, host: &mut dyn ToolHost) -> bool {
    if work.drawing.is_some() {
      if !work.drive(Input::Back, host) {
        work.drawing = None;
      }
      return true;
    }
    if work.clear_selection(host) {
      return true;
    }
    // Nothing is left to step back from: the first Escape only asks, the second one (or Enter) finishes the sketch.
    !std::mem::replace(&mut work.leave_armed, true)
  }

  /// Letters pick the drawing tools; `x` toggles construction geometry.
  fn shortcut(work: &mut Work, key: ToolKey) -> bool {
    let ToolKey::Char(c) = key else {
      return false;
    };
    let c = c.to_ascii_lowercase();
    if c == 'x' {
      work.construction = !work.construction;
      return true;
    }
    let Some((_, id)) = SHORTCUTS.iter().find(|(key, _)| *key == c) else {
      return false;
    };
    work.select_drawing(id);
    true
  }

  fn action(&mut self, name: &str, host: &mut dyn ToolHost) -> bool {
    match (self.work.as_mut(), name) {
      (None, _) => self.pick_plane(name, host),
      (Some(_), "finish") => {
        self.state = ToolState::Committed;
        true
      }
      (Some(work), "construction") => {
        work.construction = !work.construction;
        true
      }
      (Some(work), "grid") => {
        work.grid_snap = !work.grid_snap;
        true
      }
      (Some(work), "look-at") => {
        host.look_at_plane(&work.frame);
        true
      }
      (Some(work), id) => {
        work.select_drawing(id);
        true
      }
    }
  }

  fn pick_plane(&mut self, name: &str, host: &mut dyn ToolHost) -> bool {
    let plane = match name {
      "plane-xy" => PlaneRef::Origin { plane: OriginPlane::Xy },
      "plane-xz" => PlaneRef::Origin { plane: OriginPlane::Xz },
      "plane-yz" => PlaneRef::Origin { plane: OriginPlane::Yz },
      other => match other.strip_prefix("plane-step-").and_then(|n| n.parse().ok()) {
        Some(step) => PlaneRef::Construction { step: StepId(step) },
        None => return false,
      },
    };
    self.begin_new(host, plane, None);
    true
  }

  /// The construction planes of the model, for the plane buttons.
  fn refresh_planes(&mut self, host: &dyn ToolHost) {
    let (document, model) = (host.document(), host.model());
    self.planes = document
      .timeline()
      .iter()
      .filter(|step| matches!(step.kind, StepKind::ConstructionPlane(_)))
      .filter(|step| model.as_ref().is_some_and(|m| m.plane_of(step.id).is_some()))
      .map(|step| (step.id.0, step.name.clone()))
      .collect();
  }

  fn sync(&mut self, host: &mut dyn ToolHost) {
    let Some(work) = self.work.as_mut() else {
      self.refresh_planes(host);
      return;
    };
    work.scale(f64::from(host.pixel_size()));
    let synced = work.sync(&host.document());
    match synced {
      Err(()) => self.state = ToolState::Cancelled,
      Ok(true) => work.mirror_selection(host),
      Ok(false) => {}
    }
  }
}

impl Tool for SketchTool {
  fn id(&self) -> &'static str {
    ID
  }

  fn state(&self) -> ToolState {
    self.state
  }

  fn hint(&self) -> String {
    match &self.work {
      None => "Click a planar face, or choose a plane with the buttons.".into(),
      Some(work) if work.leave_armed => "Press Esc again or Enter to finish the sketch.".into(),
      Some(work) => work.drawing.as_ref().map_or_else(
        || "Pick a drawing tool, or click to select; Delete removes. Enter or Esc twice finishes the sketch.".into(),
        |drawing| drawing.hint(),
      ),
    }
  }

  fn mode(&self) -> ViewportMode {
    if self.work.is_some() {
      ViewportMode::Tool
    } else {
      ViewportMode::Select
    }
  }

  fn pick_filter(&self) -> Option<PickFilter> {
    self.work.is_none().then_some(PickFilter::Faces)
  }

  fn cursor(&self) -> &'static str {
    match self.work.as_ref().and_then(|work| work.drawing.as_ref()) {
      Some(_) => "crosshair",
      None => "default",
    }
  }

  fn overlay(&self) -> Vec<OverlayItem> {
    self.overlay.clone()
  }

  fn backdrop(&self) -> Rc<Vec<OverlayItem>> {
    Rc::clone(&self.backdrop)
  }

  #[cfg(test)]
  fn backdrop_builds(&self) -> u32 {
    self.work.as_ref().map_or(0, |work| work.backdrop_builds)
  }

  fn sketch_frame(&self) -> Option<SketchFrame> {
    self.work.as_ref().map(|work| work.frame)
  }

  fn active_sketch(&self) -> Option<StepId> {
    self.work.as_ref().map(|work| work.step)
  }

  fn palette(&self) -> Option<Palette> {
    let Some(work) = self.work.as_ref() else {
      return Some(self.plane_palette());
    };
    let active = work.drawing.as_ref().map(|drawing| drawing.id());
    let tools: Vec<PaletteButton> = buttons()
      .map(|(id, _, tip)| icon_button(id, &tool_tip(id, tip), Some(active == Some(id))))
      .collect();
    let mut groups: Vec<Vec<PaletteButton>> = Vec::new();
    let mut rest = tools.as_slice();
    for size in TOOL_GROUPS {
      let (group, tail) = rest.split_at(size);
      groups.push(group.to_vec());
      rest = tail;
    }
    groups.push(vec![
      icon_button("construction", "Construction geometry (X)", Some(work.construction)),
      icon_button("grid", "Snap to the grid", Some(work.grid_snap)),
    ]);
    groups.push(vec![icon_button("look-at", "Look at the sketch plane", None)]);
    Some(Palette {
      groups,
      finish: Some("Finish Sketch".into()),
    })
  }

  fn activate(&mut self, host: &mut dyn ToolHost) {
    self.state = ToolState::Active;
    match self.start.clone() {
      Start::Pick => self.take_selected_face(host),
      Start::Plane(plane, known) => self.begin_new(host, plane, known),
      Start::Edit(step) => self.begin_edit(host, step),
    }
  }

  fn event(&mut self, event: &ToolEvent, host: &mut dyn ToolHost) -> bool {
    self.sync(host);
    if self.state.is_over() {
      return false;
    }
    self.disarm(event);
    let used = match event {
      ToolEvent::Pointer { .. } => self.pointer(event, host),
      ToolEvent::Key { key, modifiers } if !(modifiers.ctrl || modifiers.alt) => self.key(*key, host),
      ToolEvent::Key { .. } => false,
      ToolEvent::SelectionChanged if self.work.is_none() => {
        self.take_selected_face(host);
        true
      }
      ToolEvent::SelectionChanged => false,
      ToolEvent::Action(name) => self.action(name, host),
    };
    self.refresh_overlay(host);
    used
  }

  fn tick(&mut self, _: u64, host: &mut dyn ToolHost) {
    self.sync(host);
    self.refresh_overlay(host);
  }

  fn confirm(&mut self, _: &mut dyn ToolHost) {
    self.state = ToolState::Committed;
  }

  fn cancel(&mut self, _: &mut dyn ToolHost) {
    // Every completed piece is stored already: leaving is the same as finishing.
    self.state = if self.work.is_some() {
      ToolState::Committed
    } else {
      ToolState::Cancelled
    };
  }
}

impl SketchTool {
  /// Anything but Escape or the pointer moving takes back the first Escape that asked to finish.
  fn disarm(&mut self, event: &ToolEvent) {
    let keeps = matches!(
      event,
      ToolEvent::Key {
        key: ToolKey::Escape,
        ..
      } | ToolEvent::Pointer {
        phase: PointerPhase::Move,
        ..
      }
    );
    if let (Some(work), false) = (self.work.as_mut(), keeps) {
      work.leave_armed = false;
    }
  }

  fn plane_palette(&self) -> Palette {
    let origin = vec![
      button("plane-xy", "XY", "Sketch on the XY plane"),
      button("plane-xz", "XZ", "Sketch on the XZ plane"),
      button("plane-yz", "YZ", "Sketch on the YZ plane"),
    ];
    let mut groups = vec![origin];
    let construction = self.construction_buttons();
    if !construction.is_empty() {
      groups.push(construction);
    }
    Palette { groups, finish: None }
  }

  fn construction_buttons(&self) -> Vec<PaletteButton> {
    self
      .planes
      .iter()
      .map(|(id, name)| button(&format!("plane-step-{id}"), name, "Sketch on this plane"))
      .collect()
  }
}
