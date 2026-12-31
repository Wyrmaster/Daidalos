//! The sketch tool: "New Sketch" (choose a plane, then edit) and "Edit Sketch". While a sketch is edited the tool owns
//! the left button (`ViewportMode::Tool`), shows the plane's grid and the sketch, dims the model, and runs the
//! drawing tools. Every completed piece is stored as one undo step; Finish Sketch, Enter or Escape with nothing
//! left to step back from ends the tool.

use std::rc::Rc;

use daidalos_kernel::Plane;
use daidalos_model::document::{OriginPlane, PlaneRef, StepId, StepKind};
use daidalos_model::rebuild::StepStatus;

use super::commit::{add_sketch, discard_sketch, has_projected_edges, load};
use super::constrain::kind::ConstraintTool;
use super::dimension::plan::DimTool;
use super::draw::{Input, buttons};
use super::edit::EDIT_TOOLS;
use super::grid::{button_tip, precision};
use super::snap::{SOURCES, remember};
use super::work::Work;
use crate::tools::command::Command;
use crate::tools::event::{PointerPhase, ToolEvent, ToolKey};
use crate::tools::overlay::{OverlayItem, SketchFrame};
use crate::tools::tool::{ButtonKind, Palette, PaletteButton, PopoverGroup, Tool, ToolHost, ToolState, ToolStatus};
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
  /// The step this tool made when it started a new sketch: an empty one is not kept when the tool ends.
  created: Option<StepId>,
  /// While the plane is chosen: the name of the plane or face under the pointer (FR-29).
  hovered: Option<String>,
}

/// The palette action of the button that chooses an origin plane; a click on the plane's quad sends the same one.
pub fn plane_action(plane: OriginPlane) -> &'static str {
  match plane {
    OriginPlane::Xy => "plane-xy",
    OriginPlane::Xz => "plane-xz",
    OriginPlane::Yz => "plane-yz",
  }
}

/// How the drawing tools are grouped in the bar.
const TOOL_GROUPS: [usize; 5] = [1, 2, 2, 2, 4];

fn origin_plane(plane: OriginPlane) -> Plane {
  match plane {
    OriginPlane::Xy => Plane::XY,
    OriginPlane::Xz => Plane::XZ,
    OriginPlane::Yz => Plane::YZ,
  }
}

/// How long the cursor of a text box is on, and off, in milliseconds.
const BLINK_MS: u64 = 530;

/// Whether the cursor of the text boxes is drawn at this time of the clock.
pub fn blink_on(now: u64) -> bool {
  (now / BLINK_MS) % 2 == 0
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
  match crate::keymap::live::sketch_letter_of(id) {
    Some(key) => format!("{tip} ({key})"),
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
      created: None,
      hovered: None,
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

  /// Ends sketch mode (Finish Sketch, Enter, Escape). A sketch that nothing is drawn in is not kept, a new one and a
  /// re-edited one alike: its step is removed and the owner is told (AC-13.5). A sketch with any entity (also only a
  /// point or only construction geometry) is kept. When removing is refused the owner sees why and the sketch stays
  /// open (AC-13.4).
  fn leave(&mut self, host: &mut dyn ToolHost) {
    let document = host.document();
    let empty = self
      .work
      .as_ref()
      .filter(|work| work.sketch.entity_count() == 0 && !has_projected_edges(&document, work.step));
    let Some(step) = empty.map(|work| work.step) else {
      self.state = ToolState::Committed;
      return;
    };
    let note = if self.created == Some(step) {
      "Nothing was drawn, so no sketch was added."
    } else {
      "Nothing is left in the sketch, so it was removed."
    };
    let command = Command::new("Discard empty sketch", move |document| discard_sketch(document, step));
    match host.execute(command) {
      Ok(_) => {
        host.report_error(note);
        self.state = ToolState::Committed;
      }
      Err(message) => host.report_error(&format!("The sketch could not be finished: {message}")),
    }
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
      Ok(Some(step)) => {
        self.created = Some(step);
        self.enter(host, step, frame);
      }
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
    work.adopt_bindings(&document);
    host.set_selection(Vec::new());
    // The one automatic change of the camera (FR-28): face-on to the plane, held camera given back when the sketch ends.
    host.enter_sketch_view(&frame);
    self.work = Some(work);
    self.state = ToolState::Active;
    self.refresh_overlay(host);
  }

  fn refresh_overlay(&mut self, host: &dyn ToolHost) {
    let document = host.document();
    let bounds = self.work.as_ref().and_then(|work| host.visible_bounds(&work.frame));
    if let Some(work) = self.work.as_mut() {
      work.sync_element();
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
        Self::moved(work, p, *dragged, host);
        false
      }
      (PointerPhase::Press, 1) => Self::press(work, (p, *clicks, modifiers.ctrl), host),
      (PointerPhase::Release, 1) => {
        if work.end_drag(host) {
          return true;
        }
        let finish_drag = std::mem::take(&mut work.armed) && *dragged;
        finish_drag && work.drive(Input::Click(p), host)
      }
      (PointerPhase::Release, 3) if !dragged => Self::right_click(work, host),
      _ => false,
    }
  }

  /// The pointer moved: a drawing follows it, a constraint or dimension tool hovers, a drag with the button down pulls
  /// geometry, else the thing under the pointer is highlighted.
  fn moved(work: &mut Work, p: super::geom::Pt, dragged: bool, host: &mut dyn ToolHost) {
    if work.is_project() {
      work.project_hover(host);
    } else if work.drawing.is_some() {
      work.drive(Input::Move(p), host);
    } else if work.constrain.is_some() || work.dimension.is_some() {
      work.tool_move(p, host);
    } else if !(dragged && work.drag_to(p)) {
      work.hover_at(p, host);
    }
  }

  fn right_click(work: &mut Work, host: &mut dyn ToolHost) -> bool {
    if work.drawing.is_some() {
      return work.drive(Input::Finish, host);
    }
    let had = work.has_tool();
    work.leave_modes();
    had
  }

  fn press(work: &mut Work, (p, clicks, ctrl): (super::geom::Pt, u32, bool), host: &mut dyn ToolHost) -> bool {
    if work.panel.is_some() {
      return true;
    }
    if work.is_project() {
      return work.project_click(host);
    }
    if work.drawing.is_none() {
      if !work.tool_click(p, host) {
        work.press_select((p, clicks, ctrl), host);
      }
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
    let document = host.document();
    let Some(work) = self.work.as_mut() else {
      return false;
    };
    if work.panel_key(key) {
      return true;
    }
    match key {
      ToolKey::Escape => Self::escape(work, &document, host),
      ToolKey::Enter => Self::enter_key(work, &document, host),
      ToolKey::Delete => work.delete_projection(host) || work.delete_selected(host),
      other => {
        work.element_key(other)
          || work.dimension_key(other, &document, host) == Some(true)
          || work.drive(Input::Key(other), host)
          || Self::shortcut(work, other, host)
      }
    }
  }

  fn enter_key(work: &mut Work, document: &daidalos_model::document::Document, host: &mut dyn ToolHost) -> bool {
    if let Some(used) = work.dimension_key(ToolKey::Enter, document, host) {
      return used;
    }
    if work.constrain.take().is_some() {
      return true;
    }
    work.element_enter(document, host) || work.edit_selected_dimension() || work.drive(Input::Accept, host)
  }

  fn escape(work: &mut Work, document: &daidalos_model::document::Document, host: &mut dyn ToolHost) -> bool {
    if work.cancel_drag() {
      return true;
    }
    if let Some(used) = work.dimension_key(ToolKey::Escape, document, host) {
      return used;
    }
    if let Some(picking) = work.constrain.as_mut() {
      if picking.picked.is_empty() {
        work.constrain = None;
      } else {
        picking.picked.clear();
      }
      work.touch_view();
      return true;
    }
    if work.drawing.is_some() {
      if !work.drive(Input::Back, host) {
        work.drawing = None;
      }
      return true;
    }
    if work.element_escape() || work.clear_selection(host) {
      return true;
    }
    // Nothing is left to step back from: the first Escape only asks, the second one (or Enter) finishes the sketch.
    !std::mem::replace(&mut work.leave_armed, true)
  }

  /// Letters pick the drawing tools (the letters in force, see `keymap`; by default `x` toggles construction geometry and
  /// `d` is the dimension tool) and Shift with a letter a constraint tool (the keys in force too).
  fn shortcut(work: &mut Work, key: ToolKey, host: &mut dyn ToolHost) -> bool {
    let ToolKey::Char(c) = key else {
      return false;
    };
    if let Some(tool) = crate::keymap::live::constraint_tool_of(c).and_then(|id| ConstraintTool::from_id(&id)) {
      work.start_constraint(tool, host);
      return true;
    }
    let Some(tool) = crate::keymap::live::sketch_tool_of(c) else {
      return false;
    };
    match tool.as_str() {
      "construction" => work.construction = !work.construction,
      "dimension" => work.start_dimension(DimTool::Smart),
      id => work.select_drawing(id),
    }
    true
  }

  fn action(&mut self, name: &str, host: &mut dyn ToolHost) -> bool {
    if name == "finish" && self.work.is_some() {
      self.leave(host);
      return true;
    }
    match self.work.as_mut() {
      None => self.pick_plane(name, host),
      Some(work) => Self::work_action(work, name, host),
    }
  }

  /// A button of the palette while a sketch is edited: the switches, the views, else a tool.
  fn work_action(work: &mut Work, name: &str, host: &mut dyn ToolHost) -> bool {
    match name {
      "construction" => work.construction = !work.construction,
      "grid" => work.grid_snap = !work.grid_snap,
      "look-at" => host.look_at_plane(&work.frame),
      "glyphs" => {
        work.show_constraints = !work.show_constraints;
        work.touch_view();
      }
      "status" => return work.select_offenders(host),
      id if id.starts_with("snap-") => {
        work.env.sources.toggle(&id["snap-".len()..]);
        remember(work.env.sources);
      }
      id => {
        if !work.start_tool(id, host) {
          work.select_drawing(id);
        }
      }
    }
    true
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

  fn sync(&mut self, host: &mut dyn ToolHost, now: Option<u64>) {
    let Some(work) = self.work.as_mut() else {
      self.refresh_planes(host);
      return;
    };
    work.scale(f64::from(host.pixel_size()));
    work.sync_references(host);
    work.panel_tick(host, now);
    let document = host.document();
    match work.sync(&document) {
      Err(()) => self.state = ToolState::Cancelled,
      Ok(true) => work.mirror_selection(host),
      Ok(false) => {
        work.follow(&document);
      }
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
      None => match &self.hovered {
        Some(name) => format!("{name}: click to sketch on it."),
        None => "Click a planar face, or choose a plane with the buttons.".into(),
      },
      Some(work) => Self::work_hint(work),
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

  fn origin_planes(&self) -> bool {
    self.plane_choice()
  }

  fn plane_choice(&self) -> bool {
    self.work.is_none() && matches!(self.start, Start::Pick)
  }

  fn cursor(&self) -> &'static str {
    match self.work.as_ref() {
      Some(work) if work.has_tool() => "crosshair",
      _ => "default",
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

  #[cfg(test)]
  fn layout_builds(&self) -> u32 {
    self.work.as_ref().map_or(0, |work| work.layout_builds.get())
  }

  fn sketch_frame(&self) -> Option<SketchFrame> {
    self.work.as_ref().map(|work| work.frame)
  }

  fn active_sketch(&self) -> Option<StepId> {
    self.work.as_ref().map(|work| work.step)
  }

  fn status(&self) -> Option<ToolStatus> {
    self.work.as_ref().and_then(|work| work.status())
  }

  fn palette(&self) -> Option<Palette> {
    let Some(work) = self.work.as_ref() else {
      return Some(self.plane_palette());
    };
    let active = work.active_id();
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
      icon_button("grid", &button_tip(work.grid_snap, precision()), Some(work.grid_snap)),
      icon_button(
        "project",
        &tool_tip("project", EDIT_TOOLS[8].2),
        Some(active == Some("project")),
      ),
    ]);
    groups.push(vec![
      icon_button("dimension", &DimTool::Smart.tip(), Some(active == Some("dimension"))),
      icon_button(
        "glyphs",
        "Show the constraint symbols (View menu: Sketch Constraints)",
        Some(work.show_constraints),
      ),
    ]);
    groups.push(vec![icon_button("look-at", "Look at the sketch plane", None)]);
    Some(Palette {
      groups,
      popovers: Self::popovers(active, work),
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
    self.sync(host, None);
    if self.state.is_over() {
      return false;
    }
    self.disarm(event);
    self.forget_notice(event);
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

  fn tick(&mut self, now: u64, host: &mut dyn ToolHost) {
    if let Some(work) = self.work.as_mut() {
      work.blink = blink_on(now);
    }
    self.hovered = self.plane_choice().then(|| host.hover_name()).flatten();
    self.sync(host, Some(now));
    self.refresh_overlay(host);
  }

  fn confirm(&mut self, host: &mut dyn ToolHost) {
    self.leave(host);
  }

  fn finished(&mut self, host: &mut dyn ToolHost) {
    if self.work.is_some() {
      host.leave_sketch_view();
    }
  }

  fn cancel(&mut self, host: &mut dyn ToolHost) {
    // Every completed piece is stored already: leaving is the same as finishing.
    if self.work.is_some() {
      self.leave(host);
    } else {
      self.state = ToolState::Cancelled;
    }
  }
}

impl SketchTool {
  /// The hint while a sketch is edited: a panel, a pending Escape, a refusal, the tool in use, else the general one.
  fn work_hint(work: &Work) -> String {
    if work.panel.is_some() {
      return "Pattern: set the values in the panel on the right. Enter confirms, Esc cancels.".into();
    }
    if work.leave_armed {
      return "Press Esc again or Enter to finish the sketch.".into();
    }
    if let Some(notice) = &work.notice {
      return notice.clone();
    }
    match &work.drawing {
      Some(drawing) => drawing.hint(),
      None => work
        .constrain_hint()
        .or_else(|| work.dimension_hint())
        .unwrap_or_else(|| "Pick a tool, or click to select and drag. Enter finishes the sketch.".into()),
    }
  }

  /// The constraint tools and the other dimension tools, each in a popover.
  fn popovers(active: Option<&str>, work: &Work) -> Vec<PopoverGroup> {
    let constraints = ConstraintTool::ALL
      .iter()
      .map(|tool| icon_button(tool.id(), &tool.tip(), Some(active == Some(tool.id()))))
      .collect();
    let dimensions = DimTool::ALL[1..]
      .iter()
      .map(|tool| icon_button(tool.id(), &tool.tip(), Some(active == Some(tool.id()))))
      .collect();
    vec![
      PopoverGroup {
        icon: "constraints".into(),
        tip: "Constraints: select entities first, or press one and pick them".into(),
        buttons: constraints,
        columns: 4,
        keep_open: false,
      },
      PopoverGroup {
        icon: "dimensions".into(),
        tip: "More dimensions: distance, radius, diameter, angle".into(),
        buttons: dimensions,
        columns: 4,
        keep_open: false,
      },
      PopoverGroup {
        icon: "modify".into(),
        tip: "Modify: trim, extend, offset, mirror, patterns, fillet, chamfer".into(),
        buttons: Self::modify_buttons(active),
        columns: 4,
        keep_open: false,
      },
      PopoverGroup {
        icon: "snap".into(),
        tip: "Snapping: what the pointer snaps to (hold Alt to switch snapping off)".into(),
        buttons: Self::snap_buttons(work),
        columns: 1,
        keep_open: true,
      },
    ]
  }

  /// The edit tools (the last of them, Project, has a button of its own in the bar).
  fn modify_buttons(active: Option<&str>) -> Vec<PaletteButton> {
    EDIT_TOOLS[..EDIT_TOOLS.len() - 1]
      .iter()
      .map(|(id, _, tip, _)| icon_button(id, &tool_tip(id, tip), Some(active == Some(*id))))
      .collect()
  }

  /// One toggle per snap source, with its name.
  fn snap_buttons(work: &Work) -> Vec<PaletteButton> {
    SOURCES
      .iter()
      .map(|source| PaletteButton {
        action: format!("snap-{}", source.id),
        label: source.label.to_string(),
        tip: format!("Snap to {}", source.label.to_lowercase()),
        icon: None,
        kind: ButtonKind::Toggle(work.env.sources.is_on(source.id)),
      })
      .collect()
  }

  /// A click or a key ends the explanation of a refusal that the hint showed.
  fn forget_notice(&mut self, event: &ToolEvent) {
    let ends = matches!(
      event,
      ToolEvent::Key { .. }
        | ToolEvent::Pointer {
          phase: PointerPhase::Press,
          ..
        }
    );
    if let (Some(work), true) = (self.work.as_mut(), ends) {
      work.notice = None;
      work.swallow_release = false;
    }
  }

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
    Palette {
      groups,
      popovers: Vec::new(),
      finish: None,
    }
  }

  fn construction_buttons(&self) -> Vec<PaletteButton> {
    self
      .planes
      .iter()
      .map(|(id, name)| button(&format!("plane-step-{id}"), name, "Sketch on this plane"))
      .collect()
  }
}
