//! The manual window (T-56): contents sidebar with search by name, the page, back and forward, and the footer with
//! version, author and licence. One window for the whole run: closing it only hides it (`hide_on_close`), so the page the
//! reader was on is still there when it is shown again, and nothing depends on a `closed` signal.

use super::data;
use super::links::{Target, resolve};
use super::nav::{Entry, History, Location, footer, manual_contents, search, start_page};
use super::{blocks, view};
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

const DEFAULT_WIDTH: i32 = 1000;
const DEFAULT_HEIGHT: i32 = 720;
const SIDEBAR_WIDTH: f64 = 280.0;
const PAGE_WIDTH: i32 = 820;
/// Smallest manual window: the sidebar (280) and the page, measured at 557 x 150 px, rounded up.
const MIN_WIDTH: i32 = 560;
const MIN_HEIGHT: i32 = 200;
/// Frames the window waits for a heading to get its place before it gives up scrolling to it.
const SCROLL_FRAMES: u32 = 60;

/// The manual window; see the module text.
pub struct ManualWindow {
  pub window: adw::Window,
  entries: Vec<Entry>,
  listed: RefCell<Vec<Entry>>,
  list: gtk::ListBox,
  search: gtk::SearchEntry,
  scroller: gtk::ScrolledWindow,
  holder: adw::Clamp,
  title: adw::WindowTitle,
  back: gtk::Button,
  forward: gtk::Button,
  history: RefCell<History>,
  shown: RefCell<Option<view::PageView>>,
  /// Told the page file name every time a page is shown, so it can be remembered.
  on_page: Box<dyn Fn(&str)>,
}

fn image_source() -> view::ImageSource {
  Rc::new(|dest| data::image(&super::links::normalize(dest)))
}

fn nav_button(icon: &str, tip: &str) -> gtk::Button {
  let button = gtk::Button::from_icon_name(icon);
  button.set_tooltip_text(Some(tip));
  button.update_property(&[gtk::accessible::Property::Label(tip)]);
  button
}

fn contents_row(entry: &Entry) -> gtk::ListBoxRow {
  let label = gtk::Label::builder()
    .label(&entry.title)
    .xalign(0.0)
    .ellipsize(gtk::pango::EllipsizeMode::End)
    .margin_top(6)
    .margin_bottom(6)
    .margin_start(8 + 14 * i32::from(entry.level - 1))
    .margin_end(8)
    .build();
  if entry.level == 1 {
    label.add_css_class("heading");
  }
  let row = gtk::ListBoxRow::new();
  row.set_child(Some(&label));
  row
}

impl ManualWindow {
  /// Builds the window (hidden) and shows `remembered` when that page exists, else the first page.
  pub fn new(parent: &impl IsA<gtk::Window>, remembered: &str, on_page: impl Fn(&str) + 'static) -> Rc<Self> {
    let search = gtk::SearchEntry::builder()
      .placeholder_text("Search the manual")
      .hexpand(true)
      .build();
    let list = gtk::ListBox::builder()
      .selection_mode(gtk::SelectionMode::None)
      .css_classes(["navigation-sidebar"])
      .build();
    let holder = adw::Clamp::builder()
      .maximum_size(PAGE_WIDTH)
      .margin_top(18)
      .margin_bottom(18)
      .margin_start(18)
      .margin_end(18)
      .build();
    let scroller = gtk::ScrolledWindow::builder().vexpand(true).child(&holder).build();
    let manual = Rc::new(Self {
      window: Self::frame(parent),
      entries: manual_contents(),
      listed: RefCell::default(),
      list,
      search,
      scroller,
      holder,
      title: adw::WindowTitle::new("Manual", ""),
      back: nav_button("go-previous-symbolic", "Back (Alt+Left)"),
      forward: nav_button("go-next-symbolic", "Forward (Alt+Right)"),
      history: RefCell::new(History::new(Location::page(start_page(remembered)))),
      shown: RefCell::default(),
      on_page: Box::new(on_page),
    });
    manual.assemble();
    manual.connect();
    manual.refill("");
    let start = manual.history.borrow().current().clone();
    manual.show(&start);
    manual
  }

  fn frame(parent: &impl IsA<gtk::Window>) -> adw::Window {
    let window = adw::Window::builder()
      .title("Daidalos Manual")
      .default_width(DEFAULT_WIDTH)
      .default_height(DEFAULT_HEIGHT)
      .width_request(MIN_WIDTH)
      .height_request(MIN_HEIGHT)
      .transient_for(parent)
      .destroy_with_parent(true)
      .hide_on_close(true)
      .build();
    window.set_modal(false);
    window
  }

  fn sidebar(&self) -> gtk::Widget {
    let scrolled = gtk::ScrolledWindow::builder().vexpand(true).child(&self.list).build();
    let sidebar = gtk::Box::builder()
      .orientation(gtk::Orientation::Vertical)
      .spacing(6)
      .build();
    self.search.set_margin_top(6);
    self.search.set_margin_start(6);
    self.search.set_margin_end(6);
    sidebar.append(&self.search);
    sidebar.append(&scrolled);
    sidebar.upcast()
  }

  fn footer() -> gtk::Label {
    gtk::Label::builder()
      .label(footer(crate::about::app_version(), crate::about::AUTHOR))
      .css_classes(["dim-label", "caption"])
      .margin_top(6)
      .margin_bottom(6)
      .build()
  }

  fn assemble(&self) {
    let split = adw::OverlaySplitView::builder()
      .min_sidebar_width(SIDEBAR_WIDTH)
      .max_sidebar_width(SIDEBAR_WIDTH)
      .sidebar(&self.sidebar())
      .build();
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    page.append(&self.scroller);
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    page.append(&Self::footer());
    split.set_content(Some(&page));
    let header = adw::HeaderBar::new();
    header.pack_start(&self.back);
    header.pack_start(&self.forward);
    header.set_title_widget(Some(&self.title));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&split));
    self.window.set_content(Some(&toolbar));
  }

  fn connect(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.back.connect_clicked({
      let weak = weak.clone();
      move |_| weak.upgrade().iter().for_each(|manual| manual.step(false))
    });
    self.forward.connect_clicked({
      let weak = weak.clone();
      move |_| weak.upgrade().iter().for_each(|manual| manual.step(true))
    });
    self.search.connect_search_changed({
      let weak = weak.clone();
      move |entry| {
        if let Some(manual) = weak.upgrade() {
          manual.refill(entry.text().as_str());
        }
      }
    });
    self.search.connect_activate({
      let weak = weak.clone();
      move |_| weak.upgrade().iter().for_each(|manual| manual.open_first())
    });
    self.list.connect_row_activated(move |_, row| {
      if let Some(manual) = weak.upgrade() {
        manual.open_row(usize::try_from(row.index()).unwrap_or(usize::MAX));
      }
    });
    self.add_history_keys();
  }

  /// Alt+Left and Alt+Right, as in a browser.
  fn add_history_keys(self: &Rc<Self>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(self);
    keys.connect_key_pressed(move |_, key, _, state| {
      let alt = state.contains(gtk::gdk::ModifierType::ALT_MASK);
      let forward = match key {
        gtk::gdk::Key::Left if alt => false,
        gtk::gdk::Key::Right if alt => true,
        _ => return glib::Propagation::Proceed,
      };
      weak.upgrade().iter().for_each(|manual| manual.step(forward));
      glib::Propagation::Stop
    });
    self.window.add_controller(keys);
  }

  /// Fills the contents list with the entries whose title contains `query`.
  fn refill(&self, query: &str) {
    while let Some(row) = self.list.first_child() {
      self.list.remove(&row);
    }
    let found: Vec<Entry> = search(&self.entries, query).into_iter().cloned().collect();
    for entry in &found {
      self.list.append(&contents_row(entry));
    }
    *self.listed.borrow_mut() = found;
  }

  fn open_row(self: &Rc<Self>, index: usize) {
    let place = self.listed.borrow().get(index).map(|entry| entry.location.clone());
    if let Some(place) = place {
      self.go(place);
    }
  }

  fn open_first(self: &Rc<Self>) {
    self.open_row(0);
  }

  /// The entries the contents list shows now (after a search: the matches).
  pub fn listed_titles(&self) -> Vec<String> {
    self.listed.borrow().iter().map(|entry| entry.title.clone()).collect()
  }

  /// Sets the text of the search entry, which filters the contents list.
  pub fn search_for(&self, query: &str) {
    self.search.set_text(query);
  }

  /// Goes to `place` and remembers it for back.
  pub fn go(self: &Rc<Self>, place: Location) {
    self.history.borrow_mut().visit(place.clone());
    self.show(&place);
  }

  /// A step in the history; nothing happens at its ends.
  pub fn step(self: &Rc<Self>, forward: bool) {
    let place = {
      let mut history = self.history.borrow_mut();
      if forward { history.forward() } else { history.back() }.cloned()
    };
    if let Some(place) = place {
      self.show(&place);
    }
  }

  /// Follows a link as written in a page. Web links never come here (the label hands them to the system).
  pub fn follow(self: &Rc<Self>, dest: &str) {
    let current = self.history.borrow().current().page.clone();
    match resolve(dest) {
      Target::External(_) => {}
      Target::Anchor(anchor) => self.go(Location {
        page: current,
        anchor: Some(anchor),
      }),
      Target::Page { name, anchor } if data::page(&name).is_some() => self.go(Location { page: name, anchor }),
      Target::Page { .. } => {}
    }
  }

  /// The place the reader is at.
  pub fn current(&self) -> Location {
    self.history.borrow().current().clone()
  }

  /// Whether the buttons for back and forward are usable.
  pub fn can_step(&self) -> (bool, bool) {
    let history = self.history.borrow();
    (history.can_back(), history.can_forward())
  }

  /// The widget of the page that is shown.
  pub fn page_widget(&self) -> Option<gtk::Widget> {
    self.holder.child()
  }

  /// How far the page can scroll at all (0 when it fits the window).
  pub fn scroller_range(&self) -> f64 {
    let adjustment = self.scroller.vadjustment();
    adjustment.upper() - adjustment.page_size()
  }

  /// Whether the heading with this anchor is inside the visible part of the page.
  pub fn heading_visible(&self, anchor: &str) -> bool {
    let adjustment = self.scroller.vadjustment();
    let shown = self.shown.borrow();
    let top = shown
      .as_ref()
      .and_then(|page| page.anchors.get(anchor))
      .and_then(|heading| heading.compute_point(&self.holder, &gtk::graphene::Point::new(0.0, 0.0)))
      .map(|point| f64::from(point.y()));
    top.is_some_and(|y| y >= adjustment.value() - 1.0 && y < adjustment.value() + adjustment.page_size())
  }

  /// The vertical scroll position of the page.
  pub fn scroll_position(&self) -> f64 {
    self.scroller.vadjustment().value()
  }

  fn link_handler(self: &Rc<Self>) -> view::OnLink {
    let weak = Rc::downgrade(self);
    Rc::new(move |dest| {
      let (weak, dest) = (weak.clone(), dest.to_string());
      // The label that was clicked is replaced by the new page, so this waits until its signal has finished.
      glib::idle_add_local_once(move || weak.upgrade().iter().for_each(|manual| manual.follow(&dest)));
    })
  }

  fn show(self: &Rc<Self>, place: &Location) {
    let text = data::page(&place.page).unwrap_or("# Page not found\n");
    let page = view::build(&blocks::parse(text), self.link_handler(), image_source());
    self.holder.set_child(Some(&page.widget));
    let heading = place
      .anchor
      .as_ref()
      .and_then(|anchor| page.anchors.get(anchor))
      .cloned();
    *self.shown.borrow_mut() = Some(page);
    self.title.set_title(&self.page_title(&place.page));
    let (can_back, can_forward) = self.can_step();
    self.back.set_sensitive(can_back);
    self.forward.set_sensitive(can_forward);
    (self.on_page)(&place.page);
    self.scroll_to(heading);
  }

  fn page_title(&self, page: &str) -> String {
    self
      .entries
      .iter()
      .find(|entry| entry.level == 1 && entry.location.page == page)
      .map_or_else(|| page.to_string(), |entry| entry.title.clone())
  }

  /// Scrolls to `heading` (or to the top) as soon as the page has its layout; gives up after [`SCROLL_FRAMES`] frames.
  fn scroll_to(&self, heading: Option<gtk::Widget>) {
    let adjustment = self.scroller.vadjustment();
    let Some(heading) = heading else {
      adjustment.set_value(0.0);
      return;
    };
    let target = self.holder.clone();
    let frames = std::cell::Cell::new(0_u32);
    heading.add_tick_callback(move |heading, _| {
      frames.set(frames.get() + 1);
      let placed = heading
        .compute_point(&target, &gtk::graphene::Point::new(0.0, 0.0))
        .filter(|_| heading.height() > 0);
      match placed {
        Some(point) => {
          adjustment.set_value(f64::from(point.y()));
          glib::ControlFlow::Break
        }
        None if frames.get() < SCROLL_FRAMES => glib::ControlFlow::Continue,
        None => glib::ControlFlow::Break,
      }
    });
  }

  /// Shows the window and puts the cursor in the search entry, so a tool can be found by typing its name.
  pub fn present(&self) {
    self.window.present();
    self.search.grab_focus();
  }
}
