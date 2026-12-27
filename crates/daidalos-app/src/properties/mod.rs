//! The properties panel (AC-8.3): what is selected, its numbers from the kernel (volume, surface area, bounding box of a
//! body; kind, size and position of a face or edge), the state and parameters of a step, the expression and value of a
//! parameter. The numbers of a body are calculated off the UI thread and cached per tessellated shape.

pub mod data;

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use daidalos_kernel::Kernel;
use daidalos_model::document::BodyId;
use daidalos_model::rebuild::Model;
use gtk::{gio, glib};

use self::data::{BodyFact, Properties, Section, Sources, Subject, bodies_needed, describe, subject_of};
use crate::measure::report::Line;
use crate::session::Session;
use crate::viewport::selection::SelectionStore;
use crate::viewport::widget::Viewport;

/// The name of the stack page of a form.
const FORM_PAGE: &str = "form";
/// The most calculated bodies kept.
const CACHE_LIMIT: usize = 64;

struct Cached {
  fact: BodyFact,
  /// Keeps the shape (or mesh) alive so its address, which is the key, cannot be given to another one.
  _keep: Arc<dyn Any + Send + Sync>,
}

pub struct PropertiesPanel {
  pub widget: gtk::Stack,
  content: gtk::Box,
  session: Rc<Session>,
  selection: Rc<SelectionStore>,
  viewport: Rc<Viewport>,
  cache: RefCell<HashMap<(BodyId, usize), Cached>>,
  shown: RefCell<Option<Properties>>,
  /// A form (a feature dialog) is shown instead of the details.
  form_open: Cell<bool>,
}

fn empty_page() -> gtk::Widget {
  let page = adw::StatusPage::builder()
    .icon_name("document-properties-symbolic")
    .title("Nothing Selected")
    .description("Select something to see its properties.")
    .build();
  page.add_css_class("compact");
  gtk::ScrolledWindow::builder()
    .hscrollbar_policy(gtk::PolicyType::Never)
    .child(&page)
    .build()
    .upcast()
}

/// The address of what the rebuild made for a body, with an owner that keeps it alive.
fn revision_of(model: &Model, id: BodyId) -> Option<(usize, Arc<dyn Any + Send + Sync>)> {
  if let Some(mesh) = model.mesh(id) {
    return Some((
      Arc::as_ptr(mesh) as usize,
      Arc::clone(mesh) as Arc<dyn Any + Send + Sync>,
    ));
  }
  let shape = model.body(id)?;
  Some((
    Arc::as_ptr(shape) as usize,
    Arc::clone(shape) as Arc<dyn Any + Send + Sync>,
  ))
}

fn value_label(text: &str) -> gtk::Label {
  let label = gtk::Label::new(Some(text));
  label.set_xalign(1.0);
  label.set_hexpand(true);
  label.set_wrap(true);
  label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
  label.set_selectable(true);
  label.set_justify(gtk::Justification::Right);
  label
}

fn line_row(line: &Line) -> gtk::Box {
  let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
  row.set_margin_top(6);
  row.set_margin_bottom(6);
  row.set_margin_start(12);
  row.set_margin_end(12);
  let name = gtk::Label::new(Some(&line.label));
  name.set_xalign(0.0);
  name.set_valign(gtk::Align::Start);
  name.add_css_class("dim-label");
  row.append(&name);
  row.append(&value_label(&line.value));
  row
}

fn section_widget(section: &Section) -> gtk::Box {
  let group = gtk::Box::new(gtk::Orientation::Vertical, 6);
  if let Some(title) = &section.title {
    let heading = gtk::Label::new(Some(title));
    heading.set_xalign(0.0);
    heading.add_css_class("heading");
    group.append(&heading);
  }
  let list = gtk::ListBox::new();
  list.set_selection_mode(gtk::SelectionMode::None);
  list.add_css_class("boxed-list");
  for line in &section.lines {
    list.append(&line_row(line));
  }
  group.append(&list);
  group
}

fn header_widget(properties: &Properties) -> gtk::Box {
  let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
  let icon = gtk::Image::from_icon_name(properties.icon);
  icon.set_pixel_size(32);
  header.append(&icon);
  let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
  names.set_valign(gtk::Align::Center);
  let title = gtk::Label::new(Some(&properties.title));
  title.set_xalign(0.0);
  title.set_wrap(true);
  title.add_css_class("title-3");
  names.append(&title);
  if let Some(subtitle) = &properties.subtitle {
    let sub = gtk::Label::new(Some(subtitle));
    sub.set_xalign(0.0);
    sub.add_css_class("dim-label");
    names.append(&sub);
  }
  header.append(&names);
  header
}

impl PropertiesPanel {
  pub fn new(session: &Rc<Session>, selection: &Rc<SelectionStore>, viewport: &Rc<Viewport>) -> Rc<Self> {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let scrolled = gtk::ScrolledWindow::builder()
      .hscrollbar_policy(gtk::PolicyType::Never)
      .child(&content)
      .build();
    scrolled.add_css_class("daidalos-sidebar");
    let stack = gtk::Stack::new();
    stack.add_named(&empty_page(), Some("empty"));
    stack.add_named(&scrolled, Some("details"));
    let panel = Rc::new(Self {
      widget: stack,
      content,
      session: Rc::clone(session),
      selection: Rc::clone(selection),
      viewport: Rc::clone(viewport),
      cache: RefCell::default(),
      shown: RefCell::default(),
      form_open: Cell::new(false),
    });
    panel.connect();
    panel.refresh();
    panel
  }

  fn connect(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.session.connect(move |_, change| {
      if let Some(panel) = weak.upgrade().filter(|_| change != crate::session::Change::Rebuild) {
        panel.refresh();
      }
    });
    let weak = Rc::downgrade(self);
    self.selection.connect(move |_, event| {
      if let Some(panel) = weak
        .upgrade()
        .filter(|_| event == crate::viewport::selection::SelectionEvent::Selection)
      {
        panel.refresh();
      }
    });
  }

  /// What the panel describes now.
  pub fn subject(&self) -> Subject {
    subject_of(self.selection.items(), self.session.view().focus)
  }

  /// The properties as shown (for tests and the smoke run).
  pub fn shown(&self) -> Option<Properties> {
    self.shown.borrow().clone()
  }

  /// Describes the selection again.
  pub fn refresh(self: &Rc<Self>) {
    let subject = self.subject();
    for id in bodies_needed(&subject) {
      self.ensure_fact(id);
    }
    let snapshot = self.session.snapshot();
    let geometry = |id: BodyId| self.viewport.geometry(id);
    let fact = |id: BodyId| self.fact(id);
    let properties = describe(
      &subject,
      &snapshot,
      &Sources {
        geometry: &geometry,
        fact: &fact,
      },
    );
    self.show(properties);
  }

  fn show(&self, properties: Option<Properties>) {
    if *self.shown.borrow() == properties {
      return;
    }
    while let Some(child) = self.content.first_child() {
      self.content.remove(&child);
    }
    match &properties {
      Some(properties) => {
        self.content.append(&header_widget(properties));
        for section in &properties.sections {
          self.content.append(&section_widget(section));
        }
        self.show_page("details");
      }
      None => self.show_page("empty"),
    }
    *self.shown.borrow_mut() = properties;
  }

  /// Switches the page unless a form is open (the form keeps the panel until it is closed).
  fn show_page(&self, name: &str) {
    if !self.form_open.get() {
      self.widget.set_visible_child_name(name);
    }
  }

  /// Shows a form (a feature dialog) in the panel instead of the details of the selection.
  pub fn show_form(&self, form: &impl IsA<gtk::Widget>) {
    self.close_form();
    let scrolled = gtk::ScrolledWindow::builder()
      .hscrollbar_policy(gtk::PolicyType::Never)
      .child(form)
      .build();
    scrolled.add_css_class("daidalos-sidebar");
    self.widget.add_named(&scrolled, Some(FORM_PAGE));
    self.form_open.set(true);
    self.widget.set_visible_child_name(FORM_PAGE);
  }

  /// Removes the form and shows the details again.
  pub fn close_form(&self) {
    if let Some(page) = self.widget.child_by_name(FORM_PAGE) {
      self.widget.remove(&page);
    }
    if self.form_open.replace(false) {
      let name = if self.shown.borrow().is_some() {
        "details"
      } else {
        "empty"
      };
      self.widget.set_visible_child_name(name);
    }
  }

  /// Whether a form is shown (for the smoke run).
  pub fn has_form(&self) -> bool {
    self.form_open.get()
  }

  // ----- the numbers of bodies -----

  fn fact(&self, id: BodyId) -> Option<BodyFact> {
    let model = self.session.model()?;
    let Some((key, _)) = revision_of(&model, id) else {
      return Some(BodyFact::Failed(
        "This body was not built by the last rebuild.".to_string(),
      ));
    };
    self.cache.borrow().get(&(id, key)).map(|cached| cached.fact.clone())
  }

  /// Starts the calculation for a body that has none yet.
  fn ensure_fact(self: &Rc<Self>, id: BodyId) {
    let Some(model) = self.session.model() else {
      return;
    };
    let Some((key, keep)) = revision_of(&model, id) else {
      return;
    };
    if self.cache.borrow().contains_key(&(id, key)) {
      return;
    }
    {
      let mut cache = self.cache.borrow_mut();
      if cache.len() >= CACHE_LIMIT {
        // Finished numbers can be calculated again; a calculation under way is waited for and must keep its entry.
        cache.retain(|_, cached| cached.fact == BodyFact::Pending);
      }
      cache.insert(
        (id, key),
        Cached {
          fact: BodyFact::Pending,
          _keep: keep,
        },
      );
    }
    let panel = Rc::clone(self);
    glib::spawn_future_local(async move {
      let result = gio::spawn_blocking(move || calculate(&model, id)).await;
      let fact = result.unwrap_or_else(|_| BodyFact::Failed("The calculation stopped unexpectedly.".to_string()));
      panel.finished(id, key, fact);
    });
  }

  fn finished(self: &Rc<Self>, id: BodyId, key: usize, fact: BodyFact) {
    if let Some(cached) = self.cache.borrow_mut().get_mut(&(id, key)) {
      cached.fact = fact;
    }
    self.refresh();
  }
}

/// Volume, area and bounds from the kernel (blocking: takes the kernel lock).
fn calculate(model: &Model, id: BodyId) -> BodyFact {
  let kernel = Kernel::lock();
  match model.measure(&kernel, id) {
    Ok(measure) => BodyFact::Ready(measure),
    Err(error) => BodyFact::Failed(error.to_string()),
  }
}
