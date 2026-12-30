//! The timeline along the bottom of the window (T-40): one chip per step in order, with a rollback marker that is
//! dragged to show the model at an earlier step, reordering by drag and drop, a context menu (edit, rename, suppress,
//! roll back, move, delete) and the error of a failed step on its chip. Double click edits the step. The chips only
//! show the document; every change is a session edit, so undo and redo cover it.

mod actions;
mod chip;
mod items;
mod marker;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use adw::prelude::*;
use daidalos_model::document::StepId;
use gtk::glib;

pub use items::{Item, MenuAction, items};

use crate::session::{Change, Session};

type Editable = Box<dyn Fn(StepId) -> bool>;
type Picked = Box<dyn Fn(StepId)>;

/// How a chip looks, read back from its widgets (for the smoke run).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipView {
  pub name: String,
  /// The error line under the name, when the chip shows one.
  pub error: Option<String>,
  pub tooltip: String,
  pub rolled_back: bool,
  pub suppressed: bool,
  pub selected: bool,
}

pub struct Timeline {
  /// The bar: a separator, then the strip of chips and the rebuild status.
  pub widget: gtk::Box,
  pub(crate) session: Rc<Session>,
  scrolled: gtk::ScrolledWindow,
  pub(crate) strip: gtk::Box,
  placeholder: gtk::Label,
  pub(crate) marker: gtk::Box,
  popover: gtk::PopoverMenu,
  toasts: adw::ToastOverlay,
  shown: RefCell<Vec<Item>>,
  chips: RefCell<Vec<gtk::Box>>,
  shown_gap: Cell<usize>,
  selected: Cell<Option<StepId>>,
  /// The step the context menu was opened for.
  pub(crate) target: Cell<Option<StepId>>,
  /// Whether the marker is being dragged (the chips are not replaced meanwhile).
  pub(crate) dragging: Cell<bool>,
  stale: Cell<bool>,
  editable: RefCell<Option<Editable>>,
  /// Told when a chip is selected (the window turns a sketch chip into the viewport selection).
  on_select: RefCell<Option<Picked>>,
  me: Weak<Timeline>,
}

impl Timeline {
  /// The timeline of `session`; `status` is the rebuild status shown at the right end, `toasts` takes the messages of
  /// refused moves.
  pub fn new(session: &Rc<Session>, status: &impl IsA<gtk::Widget>, toasts: &adw::ToastOverlay) -> Rc<Self> {
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let timeline = Rc::new_cyclic(|me| Self {
      widget: gtk::Box::new(gtk::Orientation::Vertical, 0),
      session: Rc::clone(session),
      scrolled: gtk::ScrolledWindow::new(),
      strip,
      placeholder: gtk::Label::new(Some("Timeline: the steps of the model appear here")),
      marker: marker::build(),
      popover: gtk::PopoverMenu::from_model(None::<&gtk::gio::MenuModel>),
      toasts: toasts.clone(),
      shown: RefCell::default(),
      chips: RefCell::default(),
      shown_gap: Cell::new(0),
      selected: Cell::new(None),
      target: Cell::new(None),
      dragging: Cell::new(false),
      stale: Cell::new(false),
      editable: RefCell::default(),
      on_select: RefCell::default(),
      me: me.clone(),
    });
    timeline.build(status);
    timeline
  }

  /// Tells the timeline which steps have an edit dialog (the tools decide).
  pub fn set_editable(&self, editable: impl Fn(StepId) -> bool + 'static) {
    *self.editable.borrow_mut() = Some(Box::new(editable));
  }

  /// Calls `picked` whenever a chip is selected by a click or a key.
  pub fn set_on_select(&self, picked: impl Fn(StepId) + 'static) {
    *self.on_select.borrow_mut() = Some(Box::new(picked));
  }

  pub(crate) fn weak(&self) -> Weak<Timeline> {
    self.me.clone()
  }

  pub(crate) fn is_editable(&self, id: StepId) -> bool {
    self.editable.borrow().as_ref().is_some_and(|editable| editable(id))
  }

  fn build(self: &Rc<Self>, status: &impl IsA<gtk::Widget>) {
    self.strip.set_margin_start(8);
    self.strip.set_margin_end(8);
    self.strip.set_margin_top(6);
    self.strip.set_margin_bottom(6);
    self.placeholder.add_css_class("dim-label");
    self.placeholder.set_hexpand(true);
    self.scrolled.set_child(Some(&self.strip));
    self.scrolled.set_hexpand(true);
    self.scrolled.set_vscrollbar_policy(gtk::PolicyType::Never);
    self.scrolled.set_propagate_natural_height(true);
    self.scrolled.set_min_content_height(56);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("toolbar");
    row.append(&self.scrolled);
    row.append(status);
    self.widget.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    self.widget.append(&row);
    self.widget.set_accessible_role(gtk::AccessibleRole::Group);
    self
      .widget
      .update_property(&[gtk::accessible::Property::Label("Timeline")]);
    self.popover.set_parent(&self.widget);
    self.popover.set_has_arrow(false);
    self.popover.set_halign(gtk::Align::Start);
    let popover = self.popover.clone();
    self.widget.connect_destroy(move |_| popover.unparent());
    actions::install(self);
    marker::connect(self);
    self.follow_session();
    self.refresh();
  }

  fn follow_session(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.session.connect(move |_, change| {
      if matches!(change, Change::Document | Change::States | Change::Model) {
        weak.upgrade().inspect(|timeline| timeline.refresh());
      }
    });
  }

  /// Shows the document: replaces the chips when a step, its state or the marker changed.
  pub fn refresh(&self) {
    if self.dragging.get() {
      self.stale.set(true);
      return;
    }
    let document = self.session.document();
    let fresh = items::items(&document);
    let gap = items::marker_gap(&document);
    if fresh == *self.shown.borrow() && gap == self.shown_gap.get() {
      return;
    }
    let grew = fresh.len() > self.shown.borrow().len();
    self.replace_chips(fresh, gap);
    if grew {
      self.scroll_to_end();
    }
  }

  /// The step whose chip has the keyboard focus.
  fn focused_step(&self) -> Option<StepId> {
    let index = self.chips.borrow().iter().position(|chip| chip.is_focus())?;
    self.shown.borrow().get(index).map(|item| item.id)
  }

  fn replace_chips(&self, fresh: Vec<Item>, gap: usize) {
    let focused = self.focused_step();
    while let Some(child) = self.strip.first_child() {
      self.strip.remove(&child);
    }
    let mut chips = Vec::with_capacity(fresh.len());
    for (index, item) in fresh.iter().enumerate() {
      if index == gap {
        self.strip.append(&self.marker);
      }
      let chip = chip::build(item, &self.weak());
      chip.set_widget_name(&chip::name_of(item.id));
      self.strip.append(&chip);
      chips.push(chip);
    }
    if gap >= fresh.len() && !fresh.is_empty() {
      self.strip.append(&self.marker);
    }
    if fresh.is_empty() {
      self.strip.append(&self.placeholder);
    }
    if self
      .selected
      .get()
      .is_some_and(|id| !fresh.iter().any(|item| item.id == id))
    {
      self.selected.set(None);
    }
    *self.shown.borrow_mut() = fresh;
    *self.chips.borrow_mut() = chips;
    self.shown_gap.set(gap);
    self.show_selection();
    self.stale.set(false);
    self.restore_view(focused);
  }

  /// After the chips were replaced: the focus goes back to the chip of the same step and the selected one is in view.
  fn restore_view(&self, focused: Option<StepId>) {
    if let Some(chip) = focused.and_then(|id| self.chip(id)) {
      chip.grab_focus();
    }
    if let Some(id) = self.selected.get() {
      self.scroll_to(id);
    }
  }

  /// Scrolls the strip so that the chip of `id` is in view (once the new chips have their place).
  pub(crate) fn scroll_to(&self, id: StepId) {
    let (scrolled, strip, chip) = (self.scrolled.clone(), self.strip.clone(), self.chip(id));
    glib::idle_add_local_once(move || {
      let Some(bounds) = chip.and_then(|chip| chip.compute_bounds(&strip)) else {
        return;
      };
      let adjustment = scrolled.hadjustment();
      let (left, right) = (
        f64::from(bounds.x()) - 8.0,
        f64::from(bounds.x() + bounds.width()) + 8.0,
      );
      if left < adjustment.value() {
        adjustment.set_value(left);
      } else if right > adjustment.value() + adjustment.page_size() {
        adjustment.set_value(right - adjustment.page_size());
      }
    });
  }

  /// Gives the chip of `id` the keyboard focus (for the smoke run).
  pub fn focus(&self, id: StepId) {
    if let Some(chip) = self.chip(id) {
      chip.grab_focus();
    }
  }

  /// The step whose chip has the keyboard focus (for the smoke run).
  pub fn focused(&self) -> Option<StepId> {
    self.focused_step()
  }

  fn scroll_to_end(&self) {
    let scrolled = self.scrolled.clone();
    glib::idle_add_local_once(move || {
      let adjustment = scrolled.hadjustment();
      adjustment.set_value(adjustment.upper() - adjustment.page_size());
    });
  }

  fn show_selection(&self) {
    let selected = self.selected.get();
    for (item, chip) in self.shown.borrow().iter().zip(self.chips.borrow().iter()) {
      if Some(item.id) == selected {
        chip.add_css_class("selected");
      } else {
        chip.remove_css_class("selected");
      }
    }
  }

  pub(crate) fn select(&self, id: StepId) {
    self.selected.set(Some(id));
    self.show_selection();
    self.scroll_to(id);
    if let Some(picked) = self.on_select.borrow().as_ref() {
      picked(id);
    }
  }

  /// The step of the selected chip.
  pub fn selected(&self) -> Option<StepId> {
    self.selected.get()
  }

  pub(crate) fn index_of(&self, id: StepId) -> Option<usize> {
    self.shown.borrow().iter().position(|item| item.id == id)
  }

  pub(crate) fn chip(&self, id: StepId) -> Option<gtk::Box> {
    let index = self.index_of(id)?;
    self.chips.borrow().get(index).cloned()
  }

  /// A message that fades away by itself.
  pub(crate) fn tell(&self, text: &str) {
    crate::toasts::show(&self.toasts, adw::Toast::new(text));
  }

  // ----- what the smoke run reads -----

  /// The steps shown, in order.
  pub fn shown(&self) -> Vec<Item> {
    self.shown.borrow().clone()
  }

  /// How the chip at `index` looks.
  pub fn chip_view(&self, index: usize) -> Option<ChipView> {
    let chip = self.chips.borrow().get(index).cloned()?;
    let item = self.shown.borrow().get(index).cloned()?;
    Some(chip::view_of(&chip, &item))
  }
}
