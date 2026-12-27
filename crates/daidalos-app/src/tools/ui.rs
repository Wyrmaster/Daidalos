//! The GTK side of the tools: the `win.tool-<id>` actions and the Create menu built from the registry, the hint line, the
//! overlay painter, the input controllers that feed the active tool (pointer, keys, selection), the clock that drives
//! previews, and the toasts.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use daidalos_model::document::StepId;
use glam::Vec2;
use gtk::gio::prelude::ActionGroupExt;
use gtk::{gio, glib};

use super::event::{DRAG_THRESHOLD, Modifiers, PointerPhase, ToolEvent, ToolKey};
use super::failure::FailureWatcher;
use super::gate::EventGate;
use super::host::AppHost;
use super::overlay::{Anchor, OverlayItem, Stroke};
use super::paint::paint;
use super::registry::ToolRegistry;
use super::tool::{Tool, ToolController, ToolHost};
use crate::properties::PropertiesPanel;
use crate::session::{Change, Session};
use crate::viewport::controls::ViewportMode;
use crate::viewport::selection::SelectionEvent;
use crate::viewport::widget::Viewport;

/// How often the active tool gets the clock.
const TICK: Duration = Duration::from_millis(30);

/// The name of the action that starts a tool.
pub fn action_name(id: &str) -> String {
  format!("tool-{id}")
}

/// The Create menu: one section per registry section.
pub fn create_menu(registry: &ToolRegistry) -> gio::Menu {
  let menu = gio::Menu::new();
  for section in registry.sections() {
    let items = gio::Menu::new();
    for def in registry.defs().iter().filter(|def| def.section == section) {
      let item = gio::MenuItem::new(Some(def.label), Some(&format!("win.{}", action_name(def.id))));
      item.set_icon(&gio::ThemedIcon::new(def.icon));
      items.append_item(&item);
    }
    menu.append_section(Some(section), &items);
  }
  menu
}

/// The hint line over the bottom of the viewport.
fn hint_label() -> gtk::Label {
  let label = gtk::Label::new(None);
  label.add_css_class("osd");
  label.add_css_class("daidalos-hint");
  label.set_halign(gtk::Align::Center);
  label.set_valign(gtk::Align::End);
  label.set_margin_bottom(14);
  label.set_wrap(true);
  label.set_max_width_chars(80);
  label.set_can_target(false);
  label.set_visible(false);
  label
}

pub struct ToolsUi {
  registry: ToolRegistry,
  controller: RefCell<ToolController>,
  host: RefCell<AppHost>,
  session: Rc<Session>,
  viewport: Rc<Viewport>,
  window: adw::ApplicationWindow,
  items: RefCell<Vec<OverlayItem>>,
  canvas: gtk::DrawingArea,
  started: Instant,
  ticking: Cell<bool>,
  watcher: Rc<FailureWatcher>,
  /// The toast overlay is kept here, not only in the host: observers toast while the host is borrowed.
  toasts: adw::ToastOverlay,
  /// Keeps Escape and Enter that arrive while a tool is being driven (see `EventGate`).
  gate: EventGate<ToolEvent>,
  /// Where the pointer was pressed, for `dragged`.
  pressed_at: Cell<Option<Vec2>>,
  /// The last pointer position over the viewport (for the snap marker).
  pointer_at: Cell<Option<Vec2>>,
}

/// What `ToolsUi::install` needs from the window.
pub struct Parts<'a> {
  pub window: &'a adw::ApplicationWindow,
  pub session: &'a Rc<Session>,
  pub viewport: &'a Rc<Viewport>,
  pub properties: &'a Rc<PropertiesPanel>,
  pub properties_split: &'a adw::OverlaySplitView,
  pub toasts: &'a adw::ToastOverlay,
}

impl ToolsUi {
  /// Builds the tool UI: actions, accelerators, overlay, hint line, controllers.
  pub fn install(app: &adw::Application, registry: ToolRegistry, parts: &Parts) -> Rc<Self> {
    let watcher = Rc::new(FailureWatcher::default());
    let hint = hint_label();
    parts.viewport.add_overlay(&hint);
    let canvas = gtk::DrawingArea::new();
    canvas.set_can_target(false);
    parts.viewport.add_overlay(&canvas);
    let host = AppHost::new(
      parts.session,
      parts.viewport,
      parts.properties,
      parts.properties_split,
      parts.toasts,
      &hint,
      &watcher,
    );
    let ui = Rc::new(Self {
      registry,
      controller: RefCell::new(ToolController::new()),
      host: RefCell::new(host),
      session: Rc::clone(parts.session),
      viewport: Rc::clone(parts.viewport),
      window: parts.window.clone(),
      items: RefCell::default(),
      canvas,
      started: Instant::now(),
      ticking: Cell::new(false),
      watcher,
      toasts: parts.toasts.clone(),
      gate: EventGate::default(),
      pressed_at: Cell::new(None),
      pointer_at: Cell::new(None),
    });
    ui.add_actions(app);
    ui.cancel_when_measuring();
    ui.follow_session();
    ui.paint_overlay();
    ui.add_input();
    ui
  }

  // ----- actions -----

  fn add_actions(self: &Rc<Self>, app: &adw::Application) {
    for def in self.registry.defs() {
      let name = action_name(def.id);
      let action = gio::SimpleAction::new(&name, None);
      let (weak, id) = (Rc::downgrade(self), def.id);
      action.connect_activate(move |_, _| {
        if let Some(ui) = weak.upgrade() {
          ui.start(id);
        }
      });
      self.window.add_action(&action);
      if let Some(accel) = def.accel {
        app.set_accels_for_action(&format!("win.{name}"), &[accel]);
      }
    }
    let edit = gio::SimpleAction::new("edit-step", Some(glib::VariantTy::UINT64));
    let weak = Rc::downgrade(self);
    edit.connect_activate(move |_, parameter| {
      let step = parameter.and_then(|value| value.get::<u64>());
      if let (Some(ui), Some(step)) = (weak.upgrade(), step) {
        ui.edit_step(StepId(step));
      }
    });
    self.window.add_action(&edit);
    self.refresh_enabled();
  }

  /// Enables each tool's action as its predicate allows.
  fn refresh_enabled(&self) {
    let snapshot = self.session.snapshot();
    for def in self.registry.defs() {
      let action = self.window.lookup_action(&action_name(def.id));
      if let Some(action) = action.and_downcast::<gio::SimpleAction>() {
        action.set_enabled((def.enabled)(&snapshot));
      }
    }
  }

  fn follow_session(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.session.connect(move |session, change| {
      let Some(ui) = weak.upgrade() else {
        return;
      };
      match change {
        Change::Document => {
          ui.refresh_enabled();
          ui.close_if_stale(session);
        }
        Change::States => ui.refresh_enabled(),
        Change::Model => {
          ui.refresh_enabled();
          ui.report_failure(session);
        }
        Change::View | Change::Rebuild => {}
      }
    });
  }

  /// AC-4.10: a step that failed in the newest model is reported.
  fn report_failure(&self, session: &Session) {
    let Some(model) = session.model() else {
      return;
    };
    if let Some(message) = self.watcher.check(&model) {
      self.toasts.add_toast(adw::Toast::new(&message));
    }
  }

  /// The document changed under an open dialog (undo, a rename, another edit): the dialog was made from the old one, so
  /// it is closed. The dialog's own commit also changes the document; then the host is borrowed and this does nothing.
  fn close_if_stale(&self, session: &Session) {
    let Some(form) = self.form() else {
      return;
    };
    if form.is_based_on(&session.document()) {
      return;
    }
    if self.with(|controller, host| controller.cancel(host)).is_some() {
      self.refresh();
      self
        .toasts
        .add_toast(adw::Toast::new("The document changed; the dialog was closed."));
    }
  }

  /// Starting the measure tool ends the active tool (both want the left button and Escape).
  fn cancel_when_measuring(self: &Rc<Self>) {
    let Some(action) = self.window.lookup_action("measure").and_downcast::<gio::SimpleAction>() else {
      return;
    };
    let weak = Rc::downgrade(self);
    action.connect_state_notify(move |action| {
      let on = action.state().and_then(|state| state.get::<bool>()).unwrap_or(false);
      if let Some(ui) = weak.upgrade().filter(|_| on) {
        ui.cancel();
      }
    });
  }

  /// Switches the measure tool off (a tool and measuring do not run together).
  fn stop_measuring(&self) {
    let on = self
      .window
      .action_state("measure")
      .and_then(|state| state.get::<bool>())
      .unwrap_or(false);
    if on {
      ActionGroupExt::activate_action(&self.window, "measure", None);
    }
  }

  // ----- starting and ending tools -----

  /// Starts the registered tool; the one that is active is cancelled first.
  pub fn start(self: &Rc<Self>, id: &str) {
    let Some(def) = self.registry.get(id) else {
      return;
    };
    self.start_tool((def.create)());
  }

  /// Opens the dialog that edits an existing step, when a registered tool owns that kind of step.
  pub fn edit_step(self: &Rc<Self>, step: StepId) {
    let document = self.session.document();
    let tool = document
      .step(step)
      .and_then(|found| self.registry.editing(&found.kind, step));
    if let Some(tool) = tool {
      self.start_tool(tool);
    }
  }

  /// Whether a step can be edited with a dialog (the browser shows "Edit" for these).
  pub fn can_edit(&self, step: StepId) -> bool {
    self
      .session
      .document()
      .step(step)
      .is_some_and(|found| self.registry.editing(&found.kind, step).is_some())
  }

  /// The form of the open dialog when the user has changed something in it.
  fn dirty_form(&self) -> Option<Rc<crate::forms::session::FormSession>> {
    self.form().filter(|form| form.is_dirty())
  }

  /// Starts `tool`; when a dialog with changes is open the user is asked first ("Discard changes?").
  fn start_tool(self: &Rc<Self>, tool: Box<dyn Tool>) {
    if self.dirty_form().is_none() {
      self.begin(tool);
      return;
    }
    let dialog = adw::AlertDialog::new(
      Some("Discard changes?"),
      Some("The open dialog has changes that are not applied. Starting another tool closes it."),
    );
    dialog.add_responses(&[("cancel", "_Keep Editing"), ("discard", "_Discard")]);
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let (weak, waiting) = (Rc::downgrade(self), Rc::new(RefCell::new(Some(tool))));
    dialog.connect_response(None, move |_, response| {
      let tool = waiting.borrow_mut().take();
      if let (Some(ui), Some(tool), "discard") = (weak.upgrade(), tool, response) {
        ui.begin(tool);
      }
    });
    dialog.present(Some(&self.window));
  }

  /// Cancels the active tool (the measure tool starting does this).
  pub fn cancel(&self) {
    self.with(|controller, host| controller.cancel(host));
    self.refresh();
  }

  fn begin(self: &Rc<Self>, tool: Box<dyn Tool>) {
    self.stop_measuring();
    self.with(|controller, host| controller.start(tool, host));
    self.refresh();
    self.start_clock();
  }

  pub fn active_tool(&self) -> Option<&'static str> {
    self
      .controller
      .try_borrow()
      .ok()
      .and_then(|controller| controller.active_id())
  }

  /// How the last tool ended (for the smoke run).
  pub fn last_end(&self) -> Option<(&'static str, super::tool::ToolState)> {
    self
      .controller
      .try_borrow()
      .ok()
      .and_then(|controller| controller.last_end())
  }

  /// The form of the open dialog (for the smoke run).
  pub fn form(&self) -> Option<Rc<crate::forms::session::FormSession>> {
    self
      .host
      .try_borrow()
      .ok()
      .and_then(|host| host.panel())
      .map(|panel| panel.form())
  }

  /// The form panel that is open (for the smoke run).
  pub fn form_panel(&self) -> Option<Rc<crate::forms::widgets::FormPanel>> {
    self.host.try_borrow().ok().and_then(|host| host.panel())
  }

  /// Runs `action` with the controller and the host; nothing happens (`None`) when a tool is already being driven,
  /// which is an event the tool itself caused, such as a selection change from its own command. Nothing that matters is
  /// lost that way: Escape and Enter go through the `EventGate` and run right after the current event, the OK and Cancel
  /// buttons only set a request on the form that the next clock tick takes, and the clock tick itself comes again.
  fn with<R>(&self, action: impl FnOnce(&mut ToolController, &mut AppHost) -> R) -> Option<R> {
    let mut controller = self.controller.try_borrow_mut().ok()?;
    let mut host = self.host.try_borrow_mut().ok()?;
    Some(action(&mut controller, &mut host))
  }

  fn now(&self) -> u64 {
    u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
  }

  // ----- the clock -----

  fn start_clock(self: &Rc<Self>) {
    if self.ticking.replace(true) {
      return;
    }
    let weak = Rc::downgrade(self);
    glib::timeout_add_local(TICK, move || {
      let Some(ui) = weak.upgrade() else {
        return glib::ControlFlow::Break;
      };
      let now = ui.now();
      ui.with(|controller, host| controller.tick(now, host));
      ui.refresh();
      let active = ui.active_tool().is_some();
      ui.ticking.set(active);
      glib::ControlFlow::from(active)
    });
  }

  /// Takes over what the tool shows: overlay, cursor.
  fn refresh(&self) {
    let Ok(controller) = self.controller.try_borrow() else {
      return;
    };
    let mut items = controller.overlay();
    if controller.active_id().is_some() {
      items.extend(self.snap_marker());
    }
    *self.items.borrow_mut() = items;
    let cursor = if controller.active_id().is_some() && self.viewport.mode() == ViewportMode::Tool {
      Some(controller.cursor())
    } else {
      None
    };
    self.viewport.widget.set_cursor_from_name(cursor);
    self.canvas.queue_draw();
  }

  // ----- the overlay -----

  fn paint_overlay(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.canvas.set_draw_func(move |_, cr, _, _| {
      if let Some(ui) = weak.upgrade() {
        paint(cr, &ui.items.borrow(), &ui.viewport);
      }
    });
    let weak = Rc::downgrade(self);
    self.canvas.add_tick_callback(move |canvas, _| {
      // The overlay follows the camera: drawn every frame while there is something to draw.
      if weak.upgrade().is_some_and(|ui| !ui.items.borrow().is_empty()) {
        canvas.queue_draw();
      }
      glib::ControlFlow::Continue
    });
  }

  // ----- input -----

  fn add_input(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.viewport.selection().connect(move |_, event| {
      if let Some(ui) = weak.upgrade().filter(|_| event == SelectionEvent::Selection) {
        ui.dispatch(&ToolEvent::SelectionChanged);
      }
    });
    self.add_pointer();
    self.add_keys();
  }

  fn modifiers(state: gtk::gdk::ModifierType) -> Modifiers {
    Modifiers {
      ctrl: state.contains(gtk::gdk::ModifierType::CONTROL_MASK),
      shift: state.contains(gtk::gdk::ModifierType::SHIFT_MASK),
      alt: state.contains(gtk::gdk::ModifierType::ALT_MASK),
    }
  }

  fn pointer(&self, (phase, button, clicks): (PointerPhase, u32, u32), at: Vec2, state: gtk::gdk::ModifierType) {
    self.pointer_at.set(Some(at));
    if self.viewport.mode() != ViewportMode::Tool {
      return;
    }
    let sketch = self
      .controller
      .try_borrow()
      .ok()
      .and_then(|controller| controller.sketch_frame())
      .and_then(|frame| {
        let ray = self.viewport.camera().ray(at);
        frame.intersect(ray.origin, ray.direction)
      });
    let pressed = match phase {
      PointerPhase::Press => self.pressed_at.replace(Some(at)),
      PointerPhase::Release => self.pressed_at.take(),
      PointerPhase::Move => self.pressed_at.get(),
    };
    self.dispatch(&ToolEvent::Pointer {
      phase,
      button,
      clicks,
      at,
      sketch,
      dragged: pressed.is_some_and(|from| from.distance(at) >= DRAG_THRESHOLD),
      modifiers: Self::modifiers(state),
    });
  }

  fn add_pointer(self: &Rc<Self>) {
    let click = gtk::GestureClick::new();
    click.set_button(0);
    for (phase, pressed) in [(PointerPhase::Press, true), (PointerPhase::Release, false)] {
      let weak = Rc::downgrade(self);
      let handler = move |gesture: &gtk::GestureClick, clicks: i32, x: f64, y: f64| {
        if let Some(ui) = weak.upgrade() {
          let info = (phase, gesture.current_button(), u32::try_from(clicks).unwrap_or(1));
          ui.pointer(info, Vec2::new(x as f32, y as f32), gesture.current_event_state());
        }
      };
      if pressed {
        click.connect_pressed(handler);
      } else {
        click.connect_released(handler);
      }
    }
    self.viewport.add_controller(click);
    let motion = gtk::EventControllerMotion::new();
    let weak = Rc::downgrade(self);
    motion.connect_motion(move |controller, x, y| {
      if let Some(ui) = weak.upgrade() {
        let at = Vec2::new(x as f32, y as f32);
        ui.pointer((PointerPhase::Move, 0, 0), at, controller.current_event_state());
      }
    });
    self.viewport.add_controller(motion);
  }

  /// Escape, Enter and Delete go to the active tool before the viewport sees them (its own Esc clears the selection).
  fn add_keys(self: &Rc<Self>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(self);
    keys.connect_key_pressed(move |_, key, _, state| {
      let Some(ui) = weak.upgrade().filter(|ui| ui.active_tool().is_some()) else {
        return glib::Propagation::Proceed;
      };
      let Some(key) = Self::tool_key(key) else {
        return glib::Propagation::Proceed;
      };
      let taken = matches!(key, ToolKey::Escape | ToolKey::Enter);
      ui.dispatch(&ToolEvent::Key {
        key,
        modifiers: Self::modifiers(state),
      });
      glib::Propagation::from(taken)
    });
    self.viewport.add_controller(keys);
  }

  fn tool_key(key: gtk::gdk::Key) -> Option<ToolKey> {
    match key {
      gtk::gdk::Key::Escape => Some(ToolKey::Escape),
      gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => Some(ToolKey::Enter),
      gtk::gdk::Key::Delete => Some(ToolKey::Delete),
      other => other.to_unicode().filter(|c| !c.is_control()).map(ToolKey::Char),
    }
  }

  /// Gives an event to the active tool. An event that arrives while the tool is being driven (an observer reacting to
  /// the tool's own command) is dropped, except Escape and Enter, which run right after the current one.
  pub fn dispatch(&self, event: &ToolEvent) {
    let keep = |event: &ToolEvent| {
      matches!(
        event,
        ToolEvent::Key {
          key: ToolKey::Escape | ToolKey::Enter,
          ..
        }
      )
    };
    self.gate.submit(event.clone(), keep, &mut |event| {
      self.with(|controller, host| controller.event(event, host));
    });
    self.refresh();
  }

  /// The snap marker: a ring where the pointer would snap to.
  fn snap_marker(&self) -> Option<OverlayItem> {
    let at = self.pointer_at.get()?;
    let point = self.host.try_borrow().ok()?.snap(at)?;
    Some(OverlayItem::Circle {
      at: Anchor::World(point.world),
      radius: 7.0,
      stroke: Stroke::Normal,
    })
  }
}
