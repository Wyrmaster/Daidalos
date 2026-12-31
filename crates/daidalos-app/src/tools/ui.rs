//! The GTK side of the tools: the `win.tool-<id>` actions and the Create/Edit menu built from the registry, the hint line, the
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

use super::bar_state::BarState;
use super::edit_bar::{EditBarState, EditButton, buttons as edit_buttons};
use super::event::{DRAG_THRESHOLD, Modifiers, PointerPhase, ToolEvent, ToolKey};
use super::failure::FailureWatcher;
use super::gate::EventGate;
use super::host::AppHost;
use super::overlay::{Anchor, OverlayItem, Stroke};
use super::paint::paint;
use super::registry::ToolRegistry;
use super::tool::{
  ButtonKind, Palette, PaletteButton, PopoverGroup, StatusTone, Tool, ToolController, ToolHost, ToolStatus,
};
use crate::properties::PropertiesPanel;
use crate::session::{Change, Session};
use crate::sketching::layer::{ProfileMarks, construction_layer, sketch_layer, visible_sketches};
use crate::viewport::controls::ViewportMode;
use crate::viewport::selection::SelectionEvent;
use crate::viewport::widget::Viewport;

/// How often the active tool gets the clock.
const TICK: Duration = Duration::from_millis(30);

/// The name of the action that starts a tool.
pub fn action_name(id: &str) -> String {
  format!("tool-{id}")
}

/// The Create/Edit menu: one section per registry section.
pub fn create_menu(registry: &ToolRegistry) -> gio::Menu {
  let menu = gio::Menu::new();
  for section in registry.sections() {
    let items = gio::Menu::new();
    for def in registry.menu_defs().filter(|def| def.section == section) {
      let item = gio::MenuItem::new(Some(def.label), Some(&format!("win.{}", action_name(def.id))));
      item.set_icon(&gio::ThemedIcon::new(def.icon));
      items.append_item(&item);
    }
    menu.append_section(Some(section), &items);
  }
  menu
}

/// The bar of buttons on the left edge of the viewport (the sketch tools): a column of icon buttons in groups.
fn palette_bar() -> gtk::Box {
  let bar = gtk::Box::new(gtk::Orientation::Vertical, 2);
  bar.add_css_class("osd");
  bar.add_css_class("daidalos-palette");
  bar.set_halign(gtk::Align::Start);
  bar.set_valign(gtk::Align::Center);
  bar.set_margin_start(10);
  bar.set_focusable(false);
  bar.set_visible(false);
  bar
}

/// The Create/Edit bar along the top left of the work area (FR-20): a row of icon buttons, one per tool, in a scrolled
/// window so that a narrow window scrolls it instead of clipping it. `follow_width` keeps it left of the view cube.
fn edit_bar() -> (gtk::ScrolledWindow, gtk::Box) {
  let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
  bar.add_css_class("osd");
  bar.add_css_class("daidalos-edit-bar");
  let scroll = gtk::ScrolledWindow::new();
  scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
  scroll.set_propagate_natural_width(true);
  scroll.set_propagate_natural_height(true);
  scroll.set_halign(gtk::Align::Start);
  scroll.set_valign(gtk::Align::Start);
  scroll.set_margin_top(super::edit_bar::BAR_TOP);
  scroll.set_margin_start(EDIT_BAR_MARGIN);
  scroll.set_overlay_scrolling(true);
  scroll.set_child(Some(&bar));
  scroll.set_visible(false);
  (scroll, bar)
}

/// The left margin of the bar, and the room it leaves for the view cube at the right (cube, its margin and a gap).
const EDIT_BAR_MARGIN: i32 = 12;
const CUBE_ROOM: i32 = (crate::viewport::cube::CUBE_SIZE + crate::viewport::cube::CUBE_MARGIN) as i32 + 12;

/// The least the bar may be wide, in a viewport too narrow for the cube room: it scrolls instead of vanishing.
const EDIT_BAR_MIN_WIDTH: i32 = 96;

/// The most the bar may be wide in a viewport of `width`: it never reaches the view cube.
pub fn edit_bar_max_width(width: i32) -> i32 {
  (width - EDIT_BAR_MARGIN - CUBE_ROOM).max(EDIT_BAR_MIN_WIDTH)
}

/// Keeps the bar's width limit in step with the viewport's width (when it is resized and once for the width it has now).
/// The 3D area reports its size while it is being painted; changing the limit there would queue a layout in the middle
/// of a frame and the bar would be skipped (placed but not drawn) until something else lays it out again, so the limit is
/// set from an idle callback, and only when it changes.
fn follow_width(scroll: &gtk::ScrolledWindow, viewport: &Rc<Viewport>) {
  let weak = scroll.downgrade();
  let limit = move |width: i32| {
    let weak = weak.clone();
    glib::idle_add_local_once(move || {
      if let Some(scroll) = weak.upgrade() {
        let wanted = edit_bar_max_width(width);
        if scroll.max_content_width() != wanted {
          scroll.set_max_content_width(wanted);
        }
      }
    });
  };
  limit(viewport.widget.width());
  viewport.connect_resized(limit);
}

/// The button that ends the sketch, in the bottom right corner of the viewport.
fn finish_button() -> gtk::Button {
  let button = gtk::Button::new();
  button.add_css_class("suggested-action");
  button.add_css_class("pill");
  button.set_halign(gtk::Align::End);
  button.set_valign(gtk::Align::End);
  button.set_margin_end(14);
  button.set_margin_bottom(14);
  button.set_focusable(false);
  button.set_focus_on_click(false);
  button.set_tooltip_text(Some("Finish the sketch (Enter)"));
  button.set_visible(false);
  button
}

/// What the canvas shows: the finished sketches, the curves of the sketch being edited (both shared, not copied when the
/// pointer moves) and what changes with every event.
#[derive(Default)]
struct Shown {
  layer: Rc<Vec<OverlayItem>>,
  backdrop: Rc<Vec<OverlayItem>>,
  live: Vec<OverlayItem>,
}

impl Shown {
  fn is_empty(&self) -> bool {
    self.layer.is_empty() && self.backdrop.is_empty() && self.live.is_empty()
  }

  /// Whether `other` looks the same (shared parts by identity, the rest by value).
  fn same_as(&self, other: &Shown) -> bool {
    Rc::ptr_eq(&self.layer, &other.layer) && Rc::ptr_eq(&self.backdrop, &other.backdrop) && self.live == other.live
  }
}

/// The status line at the top of the viewport (the constraint state of the sketch); a click selects what conflicts.
fn status_button() -> gtk::Button {
  let button = gtk::Button::new();
  button.add_css_class("osd");
  button.add_css_class("pill");
  button.add_css_class("daidalos-status");
  button.set_halign(gtk::Align::Center);
  button.set_valign(gtk::Align::Start);
  button.set_margin_top(12);
  button.set_focusable(false);
  button.set_focus_on_click(false);
  button.set_visible(false);
  button
}

/// The tone classes of the status line.
const TONES: [(StatusTone, &str); 3] = [
  (StatusTone::Good, "success"),
  (StatusTone::Warning, "warning"),
  (StatusTone::Bad, "error"),
];

/// The hint line over the bottom of the viewport.
fn hint_label() -> gtk::Label {
  let label = gtk::Label::new(None);
  label.add_css_class("osd");
  label.add_css_class("daidalos-hint");
  label.set_halign(gtk::Align::Center);
  label.set_valign(gtk::Align::End);
  label.set_margin_bottom(14);
  label.set_wrap(true);
  label.set_max_width_chars(54);
  // Room for the Finish Sketch button on the right and the palette on the left: a long hint wraps instead of running under them.
  label.set_margin_start(200);
  label.set_margin_end(200);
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
  items: RefCell<Shown>,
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
  /// The finished sketches that are shown, drawn under the tool's own items.
  layer: RefCell<Rc<Vec<OverlayItem>>>,
  /// The sketch the layer leaves out because the tool draws it.
  layer_skips: Cell<Option<StepId>>,
  /// The profile marks the layer was built with.
  layer_marks: RefCell<ProfileMarks>,
  /// The camera of the last drawn frame: the overlay is drawn again when it moved.
  drawn_pose: Cell<Option<crate::viewport::pose::Pose>>,
  /// The bar of buttons over the viewport and what it shows.
  bar: gtk::Box,
  finish: gtk::Button,
  bar_shows: RefCell<BarState>,
  /// The Create/Edit bar along the top and what it shows.
  edit: gtk::Box,
  edit_scroll: gtk::ScrolledWindow,
  edit_shows: RefCell<EditBarState>,
  /// The status line of the sketch and what it shows.
  status: gtk::Button,
  status_shows: RefCell<Option<ToolStatus>>,
  me: std::rc::Weak<ToolsUi>,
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
  pub fn install(registry: ToolRegistry, parts: &Parts) -> Rc<Self> {
    let watcher = Rc::new(FailureWatcher::default());
    // The canvas is under the hint, the bar and the buttons: its veil dims the model, not them.
    let canvas = gtk::DrawingArea::new();
    canvas.set_can_target(false);
    parts.viewport.add_overlay(&canvas);
    let hint = hint_label();
    parts.viewport.add_overlay(&hint);
    let bar = palette_bar();
    parts.viewport.add_overlay(&bar);
    let (edit_scroll, edit) = edit_bar();
    parts.viewport.add_overlay(&edit_scroll);
    follow_width(&edit_scroll, parts.viewport);
    let finish = finish_button();
    parts.viewport.add_overlay(&finish);
    let status = status_button();
    parts.viewport.add_overlay(&status);
    let host = AppHost::new(
      parts.session,
      parts.viewport,
      parts.properties,
      parts.properties_split,
      parts.toasts,
      &hint,
      &watcher,
    );
    let ui = Rc::new_cyclic(|me| Self {
      me: me.clone(),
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
      layer: RefCell::default(),
      layer_skips: Cell::new(None),
      layer_marks: RefCell::default(),
      drawn_pose: Cell::new(None),
      bar,
      finish,
      bar_shows: RefCell::default(),
      edit,
      edit_scroll,
      edit_shows: RefCell::default(),
      status,
      status_shows: RefCell::new(None),
    });
    ui.finish.connect_clicked(ui.sender("finish"));
    ui.status.connect_clicked(ui.sender("status"));
    super::context_menu::install(parts.viewport, parts.session);
    ui.add_actions();
    ui.add_view_action();
    ui.follow_keys();
    ui.cancel_when_measuring();
    ui.follow_session();
    ui.paint_overlay();
    ui.add_input();
    ui
  }

  // ----- actions -----

  fn add_actions(self: &Rc<Self>) {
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
    self.refresh_edit_bar();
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
          ui.refresh_layer();
        }
        Change::View => ui.refresh_layer(),
        Change::Rebuild | Change::Saved => {}
      }
    });
  }

  /// AC-4.10: a step that failed in the newest model is reported.
  fn report_failure(&self, session: &Session) {
    let Some(model) = session.model() else {
      return;
    };
    if let Some(message) = self.watcher.check(&model) {
      crate::toasts::show(&self.toasts, adw::Toast::new(&message));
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
      crate::toasts::show(
        &self.toasts,
        adw::Toast::new("The document changed; the dialog was closed."),
      );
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

  /// Starts a tool that the caller made (a sketch on a known plane); the one that is active is cancelled first.
  pub fn start_boxed(self: &Rc<Self>, tool: Box<dyn Tool>) {
    self.start_tool(tool);
  }

  /// The plane of the sketch tool, for the smoke run.
  pub fn sketch_frame(&self) -> Option<super::overlay::SketchFrame> {
    self
      .controller
      .try_borrow()
      .ok()
      .and_then(|controller| controller.sketch_frame())
  }

  /// Whether the palette bar is shown, and how many buttons it has (for the smoke run).
  pub fn palette_buttons(&self) -> Option<usize> {
    self
      .bar_shows
      .borrow()
      .palette()
      .map(|palette| palette.buttons().count())
  }

  /// The size of the palette bar when it is on screen (for the smoke run).
  pub fn palette_size(&self) -> Option<(i32, i32)> {
    (self.bar.is_mapped() && self.bar.width() > 0).then(|| (self.bar.width(), self.bar.height()))
  }

  /// The text of the hint line when it is visible (for the smoke run).
  pub fn hint_shown(&self) -> Option<String> {
    let host = self.host.try_borrow().ok()?;
    host.hint.is_visible().then(|| host.hint.text().to_string())
  }

  /// The overlay items now on screen (for the smoke run).
  /// The popover of the `index`th popover button of the palette bar (the smoke run opens it for a screenshot).
  pub fn palette_popover(&self, index: usize) -> Option<gtk::Popover> {
    let mut found = Vec::new();
    let mut child = self.bar.first_child();
    while let Some(widget) = child {
      if let Some(menu) = widget.downcast_ref::<gtk::MenuButton>() {
        found.extend(menu.popover());
      }
      child = widget.next_sibling();
    }
    found.into_iter().nth(index)
  }

  /// The status line that is shown over the viewport (the smoke run reads it).
  pub fn status(&self) -> Option<ToolStatus> {
    self.status_shows.borrow().clone()
  }

  pub fn overlay_items(&self) -> Vec<OverlayItem> {
    let shown = self.items.borrow();
    let all = shown.layer.iter().chain(shown.backdrop.iter()).chain(shown.live.iter());
    all.cloned().collect()
  }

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
    if controller.active_sketch() != self.layer_skips.get() {
      drop(controller);
      self.refresh_layer();
      return self.refresh();
    }
    let mut live = controller.overlay();
    if controller.active_id().is_some() {
      live.extend(self.snap_marker());
    }
    self.show_palette(controller.palette());
    self.show_edit_bar(controller.palette().is_none());
    self.show_status(controller.status());
    let shown = Shown {
      layer: Rc::clone(&self.layer.borrow()),
      backdrop: controller.backdrop(),
      live,
    };
    let changed = !self.items.borrow().same_as(&shown);
    *self.items.borrow_mut() = shown;
    let cursor = if controller.active_id().is_some() && self.viewport.mode() == ViewportMode::Tool {
      Some(controller.cursor())
    } else {
      None
    };
    self.viewport.widget.set_cursor_from_name(cursor);
    if changed {
      self.canvas.queue_draw();
    }
  }

  /// What the viewport says about profiles now: can they be picked, which is hovered, which are selected.
  fn profile_marks(&self) -> ProfileMarks {
    let selection = self.viewport.selection();
    ProfileMarks::of(self.viewport.pick_filter(), selection.hover(), &selection.items())
  }

  /// Rebuilds the layer of finished sketches (they change with the model, the eyes and the sketch being edited).
  fn refresh_layer(&self) {
    let skip = self
      .controller
      .try_borrow()
      .ok()
      .and_then(|controller| controller.active_sketch());
    self.layer_skips.set(skip);
    let marks = self.profile_marks();
    let snapshot = self.session.snapshot();
    self
      .viewport
      .set_pickable_sketches(visible_sketches(&snapshot.document, &snapshot.view, skip));
    let items = snapshot
      .model
      .as_ref()
      .map(|model| {
        let mut items = construction_layer(&snapshot.document, model, &snapshot.view);
        items.extend(sketch_layer(&snapshot.document, model, &snapshot.view, skip, &marks));
        items
      })
      .unwrap_or_default();
    *self.layer_marks.borrow_mut() = marks;
    *self.layer.borrow_mut() = Rc::new(items);
    self.canvas.queue_draw();
  }

  // ----- the status line -----

  /// Shows the status line of the tool (changed only when it differs).
  fn show_status(&self, status: Option<ToolStatus>) {
    if *self.status_shows.borrow() == status {
      return;
    }
    self.status.set_visible(status.is_some());
    for (_, class) in TONES {
      self.status.remove_css_class(class);
    }
    if let Some(status) = status.as_ref() {
      self.status.set_label(&status.text);
      self.status.set_can_target(status.clickable);
      if let Some((_, class)) = TONES.iter().find(|(tone, _)| *tone == status.tone) {
        self.status.add_css_class(class);
      }
    }
    *self.status_shows.borrow_mut() = status;
  }

  /// The window action of the View menu that shows or hides the constraint symbols.
  fn add_view_action(self: &Rc<Self>) {
    let action = gio::SimpleAction::new("sketch-constraints", None);
    let weak = Rc::downgrade(self);
    action.connect_activate(move |_, _| {
      if let Some(ui) = weak.upgrade() {
        ui.dispatch(&ToolEvent::Action("glyphs".into()));
      }
    });
    self.window.add_action(&action);
  }

  /// The tooltips of the Create/Edit bar name the keys of the tools; they are worked out again when the keys change.
  fn follow_keys(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    crate::keymap::live::on_change(move || {
      let Some(ui) = weak.upgrade() else {
        return false;
      };
      ui.edit_shows.borrow_mut().forget();
      ui.refresh_edit_bar();
      true
    });
  }

  // ----- the Create/Edit bar -----

  /// Shows or hides the bar after the document or the tool changed (not while a tool is being driven).
  fn refresh_edit_bar(&self) {
    let Ok(controller) = self.controller.try_borrow() else {
      return;
    };
    self.show_edit_bar(controller.palette().is_none());
  }

  /// The buttons the Create/Edit bar shows now, `None` while it is hidden (for the smoke run).
  pub fn edit_bar_buttons(&self) -> Option<Vec<EditButton>> {
    self.edit_shows.borrow().buttons().map(<[EditButton]>::to_vec)
  }

  /// The label of the key of a tool ("Ctrl+Shift+X") in force, `None` when it has none.
  fn shortcut_of(&self, id: &str) -> Option<String> {
    crate::keymap::live::labels(&format!("win.{}", action_name(id)))
      .into_iter()
      .next()
  }

  /// Rebuilds the bar when its buttons or its visibility changed; it is hidden while a sketch is open (the sketch
  /// palette takes its place). The buttons depend on the document only, so nothing is worked out while it is the same.
  fn show_edit_bar(&self, visible: bool) {
    let (document, model) = {
      let snapshot = self.session.snapshot();
      (snapshot.document, snapshot.model)
    };
    if !self
      .edit_shows
      .borrow()
      .needs_work(visible.then_some(&document), model.as_ref())
    {
      return;
    }
    let wanted = visible.then(|| {
      let snapshot = self.session.snapshot();
      edit_buttons(&self.registry, &snapshot, &|id| self.shortcut_of(id))
    });
    let known = self.edit_shows.borrow().needs_update(&wanted);
    if known {
      while let Some(child) = self.edit.first_child() {
        self.edit.remove(&child);
      }
      self.edit_scroll.set_visible(wanted.is_some());
      let mut last: Option<&'static str> = None;
      for button in wanted.iter().flatten() {
        if last.is_some_and(|section| section != button.section) {
          self.edit.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        }
        last = Some(button.section);
        self.edit.append(&self.edit_button(button));
      }
    }
    self
      .edit_shows
      .borrow_mut()
      .set(wanted, visible.then_some(&document), model.as_ref());
  }

  /// A button of the bar: starts the tool; disabled with the reason in the tooltip when the tool cannot run. It keeps
  /// the keyboard focus out of the viewport on a click but can be reached with Tab and used with Enter or Space.
  fn edit_button(&self, item: &EditButton) -> gtk::Widget {
    let button = gtk::Button::from_icon_name(item.icon);
    button.add_css_class("flat");
    button.set_focus_on_click(false);
    button.set_sensitive(item.enabled);
    button.set_widget_name(&format!("edit-bar-{}", item.id));
    button.set_tooltip_text(Some(&item.tip));
    button.update_property(&[gtk::accessible::Property::Label(item.label)]);
    if !item.enabled {
      button.update_property(&[gtk::accessible::Property::Description(&item.tip)]);
    }
    let (weak, id) = (self.me.clone(), item.id);
    button.connect_clicked(move |_| {
      if let Some(ui) = weak.upgrade() {
        ui.start(id);
      }
    });
    button.upcast()
  }

  // ----- the palette bar -----

  /// Shows the buttons of the tool's palette (the sketch tools); rebuilt only when they change.
  fn show_palette(&self, palette: Option<Palette>) {
    if !self.bar_shows.borrow().needs_update(&palette) {
      return;
    }
    while let Some(child) = self.bar.first_child() {
      self.bar.remove(&child);
    }
    self.bar.set_visible(palette.is_some());
    self
      .finish
      .set_visible(palette.as_ref().is_some_and(|p| p.finish.is_some()));
    if let Some(palette) = palette.as_ref() {
      self.fill_bar(palette);
    }
    self.bar_shows.borrow_mut().set(palette);
  }

  fn fill_bar(&self, palette: &Palette) {
    for (index, group) in palette.groups.iter().enumerate() {
      if index > 0 {
        self.bar.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
      }
      for item in group {
        self.bar.append(&self.bar_button(item));
      }
    }
    if !palette.popovers.is_empty() {
      self.bar.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    }
    for group in &palette.popovers {
      self.bar.append(&self.popover_button(group));
    }
    if let Some(label) = &palette.finish {
      self.finish.set_label(label);
    }
  }

  /// What a button does: tells the tool its action. The bar is rebuilt afterwards, so a click that changes nothing does
  /// not leave a wrong toggle.
  fn sender(&self, action: &str) -> impl Fn(&gtk::Button) + 'static {
    let (weak, action) = (self.me.clone(), action.to_string());
    move |_| {
      if let Some(ui) = weak.upgrade() {
        ui.bar_shows.borrow_mut().mark_stale();
        ui.dispatch(&ToolEvent::Action(action.clone()));
      }
    }
  }

  /// A button that opens a popover with a grid of the buttons of `group`; choosing one closes it.
  fn popover_button(&self, group: &PopoverGroup) -> gtk::Widget {
    let menu = gtk::MenuButton::new();
    menu.set_icon_name(&format!("daidalos-sketch-{}-symbolic", group.icon));
    menu.set_direction(gtk::ArrowType::Right);
    menu.set_tooltip_text(Some(&group.tip));
    menu.add_css_class("flat");
    menu.set_focusable(false);
    menu.set_focus_on_click(false);
    let popover = gtk::Popover::new();
    popover.add_css_class("daidalos-palette-popover");
    let grid = gtk::Grid::new();
    grid.set_row_spacing(2);
    grid.set_column_spacing(2);
    for (index, item) in group.buttons.iter().enumerate() {
      let button = self.bar_button(item);
      let weak = popover.downgrade();
      if let (Some(inner), false) = (button.downcast_ref::<gtk::Button>(), group.keep_open) {
        inner.connect_clicked(move |_| {
          if let Some(popover) = weak.upgrade() {
            popover.popdown();
          }
        });
      }
      let (column, row) = (index as u32 % group.columns, index as u32 / group.columns);
      grid.attach(&button, column as i32, row as i32, 1, 1);
    }
    popover.set_child(Some(&grid));
    menu.set_popover(Some(&popover));
    menu.upcast()
  }

  /// A button of the bar that never takes the keyboard focus (the viewport keeps it for typed numbers).
  fn bar_button(&self, item: &PaletteButton) -> gtk::Widget {
    let weak = self.me.clone();
    let action = item.action.clone();
    let send = move || {
      if let Some(ui) = weak.upgrade() {
        ui.bar_shows.borrow_mut().mark_stale();
        ui.dispatch(&ToolEvent::Action(action.clone()));
      }
    };
    let widget: gtk::Widget = match item.kind {
      ButtonKind::Toggle(on) => {
        let button = gtk::ToggleButton::new();
        button.set_active(on);
        button.connect_clicked(move |_| send());
        button.upcast()
      }
      ButtonKind::Plain => {
        let button = gtk::Button::new();
        button.connect_clicked(move |_| send());
        button.upcast()
      }
    };
    match &item.icon {
      Some(icon) => widget.downcast_ref::<gtk::Button>().map(|b| b.set_icon_name(icon)),
      None => widget.downcast_ref::<gtk::Button>().map(|b| b.set_label(&item.label)),
    };
    widget.add_css_class("flat");
    widget.set_focusable(false);
    widget.set_focus_on_click(false);
    widget.set_tooltip_text(Some(&item.tip));
    widget
  }

  // ----- the overlay -----

  fn paint_overlay(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.canvas.set_draw_func(move |_, cr, _, _| {
      if let Some(ui) = weak.upgrade() {
        let shown = ui.items.borrow();
        paint(cr, &[&shown.layer, &shown.backdrop, &shown.live], &ui.viewport);
      }
    });
    let weak = Rc::downgrade(self);
    self.canvas.add_tick_callback(move |canvas, _| {
      // The overlay follows the camera: drawn every frame while there is something to draw.
      if let Some(ui) = weak.upgrade().filter(|ui| !ui.items.borrow().is_empty()) {
        let pose = ui.viewport.camera().pose();
        if ui.drawn_pose.replace(Some(pose)) != Some(pose) {
          canvas.queue_draw();
        }
      }
      glib::ControlFlow::Continue
    });
  }

  // ----- input -----

  fn add_input(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.viewport.selection().connect(move |_, event| {
      let Some(ui) = weak.upgrade() else {
        return;
      };
      if ui.profile_marks() != *ui.layer_marks.borrow() {
        ui.refresh_layer();
      }
      if event == SelectionEvent::Selection {
        ui.dispatch(&ToolEvent::SelectionChanged);
      }
    });
    let weak = Rc::downgrade(self);
    self.viewport.connect_plane_click(move |plane| {
      if let Some(ui) = weak.upgrade() {
        ui.dispatch(&ToolEvent::Action(crate::sketching::tool::plane_action(plane).into()));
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
      let key = match key {
        ToolKey::Tab if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) => ToolKey::BackTab,
        other => other,
      };
      let always = matches!(key, ToolKey::Escape | ToolKey::Enter);
      let used = ui.dispatch(&ToolEvent::Key {
        key,
        modifiers: Self::modifiers(state),
      });
      glib::Propagation::from(always || used)
    });
    self.viewport.add_controller(keys);
  }

  fn tool_key(key: gtk::gdk::Key) -> Option<ToolKey> {
    match key {
      gtk::gdk::Key::Escape => Some(ToolKey::Escape),
      gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => Some(ToolKey::Enter),
      gtk::gdk::Key::Delete => Some(ToolKey::Delete),
      gtk::gdk::Key::BackSpace => Some(ToolKey::Backspace),
      gtk::gdk::Key::Tab => Some(ToolKey::Tab),
      gtk::gdk::Key::ISO_Left_Tab => Some(ToolKey::BackTab),
      other => other.to_unicode().filter(|c| !c.is_control()).map(ToolKey::Char),
    }
  }

  /// Gives an event to the active tool. An event that arrives while the tool is being driven (an observer reacting to
  /// the tool's own command) is dropped, except Escape and Enter, which run right after the current one.
  pub fn dispatch(&self, event: &ToolEvent) -> bool {
    let keep = |event: &ToolEvent| {
      matches!(
        event,
        ToolEvent::Key {
          key: ToolKey::Escape | ToolKey::Enter,
          ..
        }
      )
    };
    let used = Cell::new(false);
    self.gate.submit(event.clone(), keep, &mut |event| {
      let taken = self.with(|controller, host| controller.event(event, host));
      used.set(used.get() || taken == Some(true));
    });
    self.refresh();
    used.get()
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
