//! Main window: toolbar view, header bar, two overlay split views, timeline bar, actions and layout memory.

use crate::settings::{LayoutStore, WindowLayout};
use crate::{header, panels, style};
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Wait after the last change before the layout is written.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// Window widths (in `sp`) below which the properties panel and then the browser become overlays.
const COLLAPSE_PROPERTIES_BELOW: f64 = 1000.0;
const COLLAPSE_BROWSER_BELOW: f64 = 700.0;

/// Holds the current layout and writes it to the store shortly after the last change.
pub struct LayoutKeeper {
  store: Rc<LayoutStore>,
  layout: RefCell<WindowLayout>,
  generation: Cell<u64>,
}

impl LayoutKeeper {
  pub fn new(store: Rc<LayoutStore>) -> Rc<Self> {
    let layout = RefCell::new(store.load());
    Rc::new(Self {
      store,
      layout,
      generation: Cell::new(0),
    })
  }

  pub fn current(&self) -> WindowLayout {
    self.layout.borrow().clone()
  }

  /// Applies a change and schedules a save; further changes within `SAVE_DELAY` postpone it.
  pub fn update(self: &Rc<Self>, change: impl FnOnce(&mut WindowLayout)) {
    change(&mut self.layout.borrow_mut());
    let generation = self.generation.get() + 1;
    self.generation.set(generation);
    let keeper = Rc::clone(self);
    glib::timeout_add_local_once(SAVE_DELAY, move || {
      if keeper.generation.get() == generation {
        keeper.flush();
      }
    });
  }

  /// The layout as the store returns it.
  pub fn stored(&self) -> WindowLayout {
    self.store.load()
  }

  pub fn is_persistent(&self) -> bool {
    self.store.is_persistent()
  }

  /// Writes the layout now.
  pub fn flush(&self) {
    self.store.save(&self.layout.borrow());
  }
}

/// Everything the application and the smoke test need from the window.
pub struct Shell {
  pub window: adw::ApplicationWindow,
  pub browser: adw::OverlaySplitView,
  pub properties: adw::OverlaySplitView,
  pub viewport: Rc<panels::ViewportPlaceholder>,
  pub keeper: Rc<LayoutKeeper>,
}

/// How a panel toggle reads and writes its flag in the layout.
struct PanelSpec {
  action: &'static str,
  visible: fn(&WindowLayout) -> bool,
  set_visible: fn(&mut WindowLayout, bool),
}

const BROWSER: PanelSpec = PanelSpec {
  action: "toggle-browser",
  visible: |layout| layout.browser_visible,
  set_visible: |layout, value| layout.browser_visible = value,
};

const PROPERTIES: PanelSpec = PanelSpec {
  action: "toggle-properties",
  visible: |layout| layout.properties_visible,
  set_visible: |layout, value| layout.properties_visible = value,
};

fn panel_split(width: i32, visible: bool, position: gtk::PackType) -> adw::OverlaySplitView {
  let split = adw::OverlaySplitView::new();
  split.set_sidebar_position(position);
  split.set_min_sidebar_width(f64::from(width));
  split.set_max_sidebar_width(f64::from(width));
  split.set_show_sidebar(visible);
  split
}

/// Makes a toggle action that shows or hides the sidebar of `split` and remembers the choice. The action state also
/// follows the split view (it changes when the overlay is dismissed or when a breakpoint collapses it).
fn add_panel_action(
  shell_window: &adw::ApplicationWindow,
  split: &adw::OverlaySplitView,
  keeper: &Rc<LayoutKeeper>,
  spec: PanelSpec,
) {
  let initial = (spec.visible)(&keeper.current());
  let action = gio::SimpleAction::new_stateful(spec.action, None, &initial.to_variant());
  action.connect_activate(glib::clone!(
    #[weak]
    split,
    #[weak]
    keeper,
    move |action, _| {
      let show = !action.state().and_then(|state| state.get::<bool>()).unwrap_or(true);
      split.set_show_sidebar(show);
      // An overlay opened on a narrow window must not change the saved desktop preference.
      if !split.is_collapsed() {
        keeper.update(|layout| (spec.set_visible)(layout, show));
      }
    }
  ));
  split.connect_show_sidebar_notify(glib::clone!(
    #[weak]
    action,
    move |split| action.set_state(&split.shows_sidebar().to_variant())
  ));
  split.connect_collapsed_notify(glib::clone!(
    #[weak]
    keeper,
    move |split| split.set_show_sidebar(!split.is_collapsed() && (spec.visible)(&keeper.current()))
  ));
  shell_window.add_action(&action);
}

fn add_placeholder_actions(window: &adw::ApplicationWindow) {
  for name in ["new", "open", "save", "undo", "redo"] {
    let action = gio::SimpleAction::new(name, None);
    action.set_enabled(false);
    window.add_action(&action);
  }
}

/// Adds a breakpoint that collapses `splits` below `width`. Only the last matching breakpoint is active, so each
/// narrower breakpoint lists every split it needs collapsed.
fn collapse_below(window: &adw::ApplicationWindow, width: f64, splits: &[&adw::OverlaySplitView]) {
  let condition =
    adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MaxWidth, width, adw::LengthUnit::Sp);
  let breakpoint = adw::Breakpoint::new(condition);
  for split in splits {
    breakpoint.add_setter(*split, "collapsed", Some(&true.to_value()));
  }
  window.add_breakpoint(breakpoint);
}

/// Copies the live window state into the layout and writes it. Size is only taken from a normal (not maximized) window.
fn save_window_state(window: &adw::ApplicationWindow, keeper: &Rc<LayoutKeeper>) {
  let maximized = window.is_maximized();
  let (width, height) = (window.width(), window.height());
  keeper.update(|layout| {
    layout.maximized = maximized;
    if !maximized && width > 0 && height > 0 {
      layout.width = width;
      layout.height = height;
    }
  });
  keeper.flush();
}

fn set_palette_updates(viewport: &Rc<panels::ViewportPlaceholder>) {
  let manager = adw::StyleManager::default();
  let refresh = glib::clone!(
    #[weak]
    viewport,
    move |manager: &adw::StyleManager| viewport.apply(&style::current_palette(manager))
  );
  manager.connect_dark_notify(refresh.clone());
  manager.connect_accent_color_rgba_notify(refresh);
}

/// Builds the main window (not yet presented).
pub fn build(app: &adw::Application, store: Rc<LayoutStore>) -> Shell {
  let keeper = LayoutKeeper::new(store);
  let layout = keeper.current();

  let viewport = Rc::new(panels::ViewportPlaceholder::new());
  viewport.install();
  set_palette_updates(&viewport);

  let properties = panel_split(layout.properties_width, layout.properties_visible, gtk::PackType::End);
  properties.set_sidebar(Some(&panels::properties_placeholder()));
  properties.set_content(Some(&viewport.widget));
  let browser = panel_split(layout.browser_width, layout.browser_visible, gtk::PackType::Start);
  browser.set_sidebar(Some(&panels::browser_placeholder()));
  browser.set_content(Some(&properties));

  let toolbar = adw::ToolbarView::new();
  toolbar.add_top_bar(&header::build(app));
  toolbar.add_bottom_bar(&panels::timeline_placeholder());
  toolbar.set_content(Some(&browser));

  let window = adw::ApplicationWindow::builder()
    .application(app)
    .title(crate::about::APP_NAME)
    .default_width(layout.width)
    .default_height(layout.height)
    .maximized(layout.maximized)
    .content(&toolbar)
    .build();
  collapse_below(&window, COLLAPSE_PROPERTIES_BELOW, &[&properties]);
  collapse_below(&window, COLLAPSE_BROWSER_BELOW, &[&browser, &properties]);
  add_placeholder_actions(&window);
  add_panel_action(&window, &browser, &keeper, BROWSER);
  add_panel_action(&window, &properties, &keeper, PROPERTIES);
  window.connect_close_request(glib::clone!(
    #[strong]
    keeper,
    move |window| {
      save_window_state(window, &keeper);
      glib::Propagation::Proceed
    }
  ));
  Shell {
    window,
    browser,
    properties,
    viewport,
    keeper,
  }
}
