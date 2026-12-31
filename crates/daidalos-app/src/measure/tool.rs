//! The measure tool as a mode of the viewport (AC-8.2): it only reads the selection, so picking works as always. While
//! it is on, a card over the viewport lists distance, angle, radius and size of the selected things (updated when the
//! selection or the model changes, calculated off the UI thread), and a line joins the two closest points. Esc or the
//! toggle ends it; the card can be copied.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use adw::prelude::*;
use daidalos_model::document::BodyId;
use glam::Vec3;
use gtk::glib;

use super::extract::measure_selection;
use super::report::{Line, Measurement};
use crate::session::{Change, Session};
use crate::viewport::geometry::BodyGeometry;
use crate::viewport::selection::{SelectionEvent, SelectionItem};
use crate::viewport::widget::Viewport;

const HINT: &str = "Select two faces, edges, vertices or bodies, or sketch edges, vertices or profiles, for their \
                    distance and angle. One circle, bore, body or profile shows its radius, size, area or perimeter. \
                    Esc ends the tool.";

type ChangeHandler = Box<dyn Fn(bool)>;

pub struct MeasureTool {
  viewport: Rc<Viewport>,
  session: Rc<Session>,
  card: gtk::Box,
  lines: gtk::Box,
  hint: gtk::Label,
  overlay: gtk::DrawingArea,
  active: Cell<bool>,
  /// Counts the requests; a running calculation stops when it is not the newest any more.
  generation: Arc<AtomicU64>,
  /// Where the closest points were on screen when the overlay was last drawn.
  drawn_at: Cell<Option<(glam::Vec2, glam::Vec2)>>,
  result: RefCell<Measurement>,
  tick: RefCell<Option<gtk::TickCallbackId>>,
  on_change: RefCell<Option<ChangeHandler>>,
}

fn title_bar() -> (gtk::Box, gtk::Button, gtk::Button) {
  let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
  let title = gtk::Label::new(Some("Measure"));
  title.add_css_class("heading");
  title.set_hexpand(true);
  title.set_xalign(0.0);
  bar.append(&title);
  let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
  copy.set_tooltip_text(Some("Copy the numbers (Ctrl+C)"));
  let close = gtk::Button::from_icon_name("window-close-symbolic");
  close.set_tooltip_text(Some("End measuring (Esc)"));
  for button in [&copy, &close] {
    button.add_css_class("flat");
    button.add_css_class("circular");
    bar.append(button);
  }
  (bar, copy, close)
}

fn line_widget(line: &Line) -> gtk::Box {
  let row = gtk::Box::new(gtk::Orientation::Horizontal, 28);
  row.set_tooltip_text(line.hint.as_deref());
  let name = gtk::Label::new(Some(&line.label));
  name.set_xalign(0.0);
  name.set_hexpand(true);
  name.add_css_class("dim-label");
  let value = gtk::Label::new(Some(&line.value));
  value.set_xalign(1.0);
  value.set_selectable(true);
  value.add_css_class("numeric");
  row.append(&name);
  row.append(&value);
  row
}

impl MeasureTool {
  pub fn new(viewport: &Rc<Viewport>, session: &Rc<Session>) -> Rc<Self> {
    let (bar, copy, close) = title_bar();
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let hint = gtk::Label::new(Some(HINT));
    hint.set_wrap(true);
    hint.set_xalign(0.0);
    hint.set_max_width_chars(34);
    hint.add_css_class("dim-label");
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    for child in [bar.upcast_ref::<gtk::Widget>(), lines.upcast_ref(), hint.upcast_ref()] {
      card.append(child);
    }
    card.add_css_class("card");
    card.add_css_class("daidalos-measure");
    card.set_margin_top(crate::tools::edit_bar::BELOW_BAR);
    card.set_margin_start(12);
    card.set_halign(gtk::Align::Start);
    card.set_valign(gtk::Align::Start);
    card.set_width_request(280);
    for child in [bar.upcast_ref::<gtk::Widget>(), lines.upcast_ref(), hint.upcast_ref()] {
      child.set_margin_start(14);
      child.set_margin_end(14);
    }
    bar.set_margin_top(8);
    lines.set_margin_bottom(8);
    hint.set_margin_bottom(14);
    card.set_visible(false);
    let overlay = gtk::DrawingArea::new();
    overlay.set_can_target(false);
    overlay.set_visible(false);
    let tool = Rc::new(Self {
      viewport: Rc::clone(viewport),
      session: Rc::clone(session),
      card,
      lines,
      hint,
      overlay,
      active: Cell::new(false),
      generation: Arc::new(AtomicU64::new(0)),
      drawn_at: Cell::new(None),
      result: RefCell::default(),
      tick: RefCell::default(),
      on_change: RefCell::default(),
    });
    tool.wire(&copy, &close);
    tool
  }

  fn wire(self: &Rc<Self>, copy: &gtk::Button, close: &gtk::Button) {
    self.viewport.add_overlay(&self.overlay);
    self.viewport.add_overlay(&self.card);
    let weak = Rc::downgrade(self);
    copy.connect_clicked(move |_| {
      weak.upgrade().inspect(|tool| tool.copy());
    });
    let weak = Rc::downgrade(self);
    close.connect_clicked(move |_| {
      weak.upgrade().inspect(|tool| tool.set_active(false));
    });
    self.draw_link();
    self.follow();
    self.add_keys();
  }

  fn follow(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.viewport.selection().connect(move |_, event| {
      if let Some(tool) = weak.upgrade().filter(|_| event == SelectionEvent::Selection) {
        tool.update();
      }
    });
    let weak = Rc::downgrade(self);
    self.session.connect(move |_, change| {
      if let Some(tool) = weak.upgrade().filter(|_| change == Change::Model) {
        tool.update();
      }
    });
  }

  /// Esc ends the tool (before the viewport's own Esc, which clears the selection); Ctrl+C copies the card.
  fn add_keys(self: &Rc<Self>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(self);
    keys.connect_key_pressed(move |_, key, _, state| {
      let Some(tool) = weak.upgrade().filter(|tool| tool.active.get()) else {
        return glib::Propagation::Proceed;
      };
      let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
      match (key, ctrl) {
        (gtk::gdk::Key::Escape, false) => tool.set_active(false),
        (gtk::gdk::Key::c | gtk::gdk::Key::C, true) => tool.copy(),
        _ => return glib::Propagation::Proceed,
      }
      glib::Propagation::Stop
    });
    self.viewport.add_controller(keys);
  }

  /// Calls `change` whenever the tool is switched on or off (the window keeps its action state in step).
  pub fn connect_active(&self, change: impl Fn(bool) + 'static) {
    *self.on_change.borrow_mut() = Some(Box::new(change));
  }

  pub fn is_active(&self) -> bool {
    self.active.get()
  }

  /// The numbers on the card now.
  pub fn result(&self) -> Measurement {
    self.result.borrow().clone()
  }

  /// Whether the card is shown (for the smoke test).
  pub fn card_visible(&self) -> bool {
    self.card.is_visible()
  }

  pub fn toggle(self: &Rc<Self>) {
    self.set_active(!self.active.get());
  }

  pub fn set_active(self: &Rc<Self>, on: bool) {
    if self.active.replace(on) == on {
      return;
    }
    self.card.set_visible(on);
    self.overlay.set_visible(on);
    if on {
      self.start_redrawing();
      self.update();
    } else {
      self.generation.fetch_add(1, Ordering::Relaxed);
      self.stop_redrawing();
      self.show(Measurement::default());
    }
    if let Some(change) = &*self.on_change.borrow() {
      change(on);
    }
  }

  /// The line follows the camera: every frame while the tool is on the closest points are projected, and the overlay is
  /// drawn again only when they moved on screen.
  fn start_redrawing(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    let id = self.overlay.add_tick_callback(move |_, _| {
      if let Some(tool) = weak.upgrade() {
        tool.redraw_if_moved();
      }
      glib::ControlFlow::Continue
    });
    *self.tick.borrow_mut() = Some(id);
  }

  /// The closest points of the measurement on screen, if there is a line.
  fn link_on_screen(&self) -> Option<(glam::Vec2, glam::Vec2)> {
    let (a, b) = self.result.borrow().link?;
    let project = |p: glam::DVec3| self.viewport.project(Vec3::new(p.x as f32, p.y as f32, p.z as f32));
    Some((project(a)?, project(b)?))
  }

  fn redraw_if_moved(&self) {
    let now = self.link_on_screen();
    if self.drawn_at.replace(now) != now {
      self.overlay.queue_draw();
    }
  }

  fn stop_redrawing(&self) {
    if let Some(id) = self.tick.borrow_mut().take() {
      id.remove();
    }
  }

  pub fn copy(&self) {
    let text = self.result.borrow().text();
    if !text.is_empty() {
      self.card.clipboard().set_text(&text);
    }
  }

  // ----- calculating -----

  /// Measures the selection again, off the UI thread; a result that arrives after a newer request is dropped.
  pub fn update(self: &Rc<Self>) {
    if !self.active.get() {
      return;
    }
    let items = self.viewport.selection().items();
    let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
    let latest = Arc::clone(&self.generation);
    if items.is_empty() {
      self.show(Measurement::default());
      return;
    }
    let geometries = self.geometries_of(&items);
    let model = self.session.model();
    let tool = Rc::clone(self);
    glib::spawn_future_local(async move {
      let work = crate::workers::blocking(move || {
        let lookup = |id: BodyId| {
          geometries
            .iter()
            .find(|(body, _)| *body == id)
            .map(|(_, g)| Arc::clone(g))
        };
        let stale = || latest.load(Ordering::Relaxed) != generation;
        measure_selection(&items, lookup, model.as_deref(), &stale)
      });
      let measurement = work.await.unwrap_or_default();
      if tool.generation.load(Ordering::Relaxed) == generation && tool.active.get() {
        tool.show(measurement);
      }
    });
  }

  fn geometries_of(&self, items: &[SelectionItem]) -> Vec<(BodyId, Arc<BodyGeometry>)> {
    let mut bodies: Vec<BodyId> = items.iter().filter_map(SelectionItem::body).collect();
    bodies.sort();
    bodies.dedup();
    bodies
      .into_iter()
      .filter_map(|id| self.viewport.geometry(id).map(|geometry| (id, geometry)))
      .collect()
  }

  fn show(&self, measurement: Measurement) {
    while let Some(child) = self.lines.first_child() {
      self.lines.remove(&child);
    }
    for line in &measurement.lines {
      self.lines.append(&line_widget(line));
    }
    self.hint.set_visible(measurement.is_empty());
    self.lines.set_visible(!measurement.is_empty());
    *self.result.borrow_mut() = measurement;
    self.overlay.queue_draw();
  }

  // ----- the line between the closest points -----

  fn draw_link(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.overlay.set_draw_func(move |_, cr, _, _| {
      if let Some(tool) = weak.upgrade() {
        tool.paint(cr);
      }
    });
  }

  fn paint(&self, cr: &gtk::cairo::Context) {
    let measurement = self.result.borrow();
    let Some((a, b)) = measurement.link else {
      return;
    };
    let project = |p: glam::DVec3| self.viewport.project(Vec3::new(p.x as f32, p.y as f32, p.z as f32));
    let (Some(from), Some(to)) = (project(a), project(b)) else {
      return;
    };
    let [r, g, blue, _] = self.viewport.colors().selection;
    cr.set_source_rgba(f64::from(r), f64::from(g), f64::from(blue), 1.0);
    cr.set_line_width(2.0);
    cr.set_dash(&[6.0, 4.0], 0.0);
    cr.move_to(f64::from(from.x), f64::from(from.y));
    cr.line_to(f64::from(to.x), f64::from(to.y));
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
    for end in [from, to] {
      cr.arc(f64::from(end.x), f64::from(end.y), 4.0, 0.0, std::f64::consts::TAU);
      let _ = cr.fill();
    }
    let label = measurement
      .lines
      .iter()
      .find(|line| line.label == "Distance")
      .map(|line| line.value.clone());
    if let Some(text) = label {
      self.paint_label(cr, &text, (from + to) * 0.5);
    }
  }

  /// The distance on a pill (background colour, thin accent border) so it reads over any part of the model.
  fn paint_label(&self, cr: &gtk::cairo::Context, text: &str, at: glam::Vec2) {
    cr.set_font_size(13.0);
    let Ok(extents) = cr.text_extents(text) else {
      return;
    };
    let (pad, radius) = (6.0, 9.0);
    let (x, y) = (f64::from(at.x) + 10.0, f64::from(at.y) - 10.0);
    let (width, height) = (extents.width() + 2.0 * pad, extents.height() + 2.0 * pad);
    let top = y - height + pad;
    let tau = std::f64::consts::TAU;
    cr.new_sub_path();
    cr.arc(x + width - radius, top + radius, radius, -tau / 4.0, 0.0);
    cr.arc(x + width - radius, top + height - radius, radius, 0.0, tau / 4.0);
    cr.arc(x + radius, top + height - radius, radius, tau / 4.0, tau / 2.0);
    cr.arc(x + radius, top + radius, radius, tau / 2.0, 3.0 * tau / 4.0);
    cr.close_path();
    let colors = self.viewport.colors();
    let [br, bg, bb, _] = colors.background;
    cr.set_source_rgba(f64::from(br), f64::from(bg), f64::from(bb), 0.88);
    let _ = cr.fill_preserve();
    let [r, g, b, _] = colors.selection;
    cr.set_source_rgba(f64::from(r), f64::from(g), f64::from(b), 1.0);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
    let [tr, tg, tb, _] = colors.cube_text;
    cr.set_source_rgba(f64::from(tr), f64::from(tg), f64::from(tb), 1.0);
    cr.move_to(x + pad - extents.x_bearing(), top + pad - extents.y_bearing());
    let _ = cr.show_text(text);
  }
}
