//! Main window: toolbar view, header bar, two overlay split views, timeline, actions and layout memory.

use crate::browser::Browser;
use crate::files::Files;
use crate::manual::Manual;
use crate::measure::tool::MeasureTool;
use crate::parameters::dialog::ParametersDialog;
use crate::properties::PropertiesPanel;
use crate::session::{Session, drive};
use crate::settings::{LayoutStore, MeshPreset, WindowLayout};
use crate::timeline::Timeline;
use crate::tools::builtin;
use crate::tools::ui::{Parts, ToolsUi, create_menu};
use crate::transfer::Transfer;
use crate::viewport::actions;
use crate::viewport::selection::SelectionItem;
use crate::viewport::widget::Viewport;
use crate::{header, panels, style};
use adw::prelude::*;
use daidalos_model::document::StepKind;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Wait after the last change before the layout is written.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// Window widths (in `sp`) below which the properties panel and then the browser become overlays.
const COLLAPSE_PROPERTIES_BELOW: f64 = 1000.0;
const COLLAPSE_BROWSER_BELOW: f64 = 760.0;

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

  /// Sets the work-area scheme through the store, as the settings window does; the watcher repaints (smoke parts).
  pub fn set_work_area(&self, scheme: crate::settings::work_area::WorkAreaScheme) {
    self.store.set_work_area(scheme);
  }

  /// The layout as the store returns it.
  pub fn stored(&self) -> WindowLayout {
    self.store.load()
  }

  /// Follows the mesh preset setting: the layout in memory is updated (so a later save keeps it) and `on_change` runs.
  pub fn follow_mesh_preset(self: &Rc<Self>, on_change: impl Fn(MeshPreset) + 'static) {
    let keeper = Rc::downgrade(self);
    self.store.connect_mesh_preset(move |preset| {
      if let Some(keeper) = keeper.upgrade().filter(|keeper| keeper.current().mesh_preset != preset) {
        keeper.update(|layout| layout.mesh_preset = preset);
      }
      on_change(preset);
    });
  }

  pub fn is_persistent(&self) -> bool {
    self.store.is_persistent()
  }

  /// Writes the layout now.
  pub fn flush(&self) {
    // Saving can emit settings signals whose handlers touch the layout, so no borrow is held meanwhile.
    let layout = self.layout.borrow().clone();
    self.store.save(&layout);
  }
}

/// Everything the application and the smoke test need from the window.
pub struct Shell {
  pub window: adw::ApplicationWindow,
  pub browser: adw::OverlaySplitView,
  pub properties: adw::OverlaySplitView,
  pub viewport: Rc<Viewport>,
  /// The document being edited, its history and its rebuilds.
  pub session: Rc<Session>,
  pub browser_panel: Rc<Browser>,
  pub properties_panel: Rc<PropertiesPanel>,
  pub timeline: Rc<Timeline>,
  pub measure: Rc<MeasureTool>,
  /// The tools (feature dialogs now; sketch tools later) and their UI.
  pub tools: Rc<ToolsUi>,
  /// Keeps the panel colour provider alive (the style manager callbacks only hold it weakly).
  pub _panel_style: Rc<panels::PanelStyle>,
  pub keeper: Rc<LayoutKeeper>,
  /// New, Open, Save, recent files, autosave and recovery (`None` only when the header has no title widget).
  pub files: Option<Rc<Files>>,
  /// Export and import of 3D files.
  pub transfer: Rc<Transfer>,
  /// The manual window (F1, Help in the main menu).
  pub manual: Rc<Manual>,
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

/// A click on the chip of a sketch in the timeline selects the sketch in the viewport (FR-16: the pick of a form field).
fn select_sketch_chips(timeline: &Rc<Timeline>, session: &Rc<Session>, viewport: &Rc<Viewport>) {
  let (weak_session, weak_viewport) = (Rc::downgrade(session), Rc::downgrade(viewport));
  let on_document = weak_viewport.clone();
  timeline.set_on_select(move |id| {
    let (Some(session), Some(viewport)) = (weak_session.upgrade(), weak_viewport.upgrade()) else {
      return;
    };
    let is_sketch = session
      .document()
      .step(id)
      .is_some_and(|step| matches!(step.kind, StepKind::Sketch(_)));
    if is_sketch {
      viewport.selection().set([SelectionItem::Sketch { sketch: id.0 }]);
    }
  });
  // A sketch that an undo or a delete removed leaves the selection with its elements and profiles.
  session.connect(move |session, change| {
    if matches!(change, crate::session::Change::Document)
      && let Some(viewport) = on_document.upgrade()
    {
      let document = session.document();
      viewport
        .selection()
        .retain_sketches(|sketch| document.step(daidalos_model::document::StepId(sketch)).is_some());
    }
  });
}

/// Undo and Redo work on the session's history.
fn add_history_actions(window: &adw::ApplicationWindow, session: &Rc<Session>) {
  for name in ["undo", "redo"] {
    let action = gio::SimpleAction::new(name, None);
    let session = Rc::clone(session);
    action.connect_activate(move |_, _| {
      if name == "undo" {
        session.undo();
      } else {
        session.redo();
      }
    });
    window.add_action(&action);
  }
  follow_history(window, session);
}

/// Enables Undo and Redo as the history allows.
fn follow_history(window: &adw::ApplicationWindow, session: &Rc<Session>) {
  let refresh = glib::clone!(
    #[weak]
    window,
    move |session: &Session| {
      for (name, enabled) in [("undo", session.can_undo()), ("redo", session.can_redo())] {
        if let Some(action) = window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
          action.set_enabled(enabled);
        }
      }
    }
  );
  refresh(session);
  session.connect(move |session, _| refresh(session));
}

/// `win.parameters`: the Parameters dialog.
fn add_parameters_action(window: &adw::ApplicationWindow, session: &Rc<Session>) {
  let action = gio::SimpleAction::new("parameters", None);
  let (weak_window, session) = (window.downgrade(), Rc::clone(session));
  action.connect_activate(move |_, _| {
    if let Some(window) = weak_window.upgrade() {
      ParametersDialog::present(&session, &window);
    }
  });
  window.add_action(&action);
}

/// `win.measure`: the state of the measure tool.
fn add_measure_action(window: &adw::ApplicationWindow, tool: &Rc<MeasureTool>) {
  let action = gio::SimpleAction::new_stateful("measure", None, &false.to_variant());
  let target = Rc::clone(tool);
  action.connect_activate(move |_, _| target.toggle());
  window.add_action(&action);
  tool.connect_active(glib::clone!(
    #[weak]
    action,
    move |on| action.set_state(&on.to_variant())
  ));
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

fn set_palette_updates(panels: &Rc<panels::PanelStyle>, viewport: &Rc<Viewport>) {
  let manager = adw::StyleManager::default();
  let refresh = glib::clone!(
    #[weak]
    panels,
    #[weak]
    viewport,
    move |manager: &adw::StyleManager| {
      let palette = style::current_palette(manager);
      panels.apply(&palette);
      viewport.set_palette(&palette);
    }
  );
  manager.connect_dark_notify(refresh.clone());
  if style::has_accent_colour() {
    manager.connect_notify_local(Some(style::ACCENT_PROPERTY), move |manager, _| refresh(manager));
  }
}

/// Keeps the viewport's automatic fit in step with the setting "Auto-fit view": its value now and every change.
fn follow_auto_fit(store: &Rc<LayoutStore>, viewport: &Rc<Viewport>) {
  viewport.set_auto_fit(store.auto_fit());
  let weak = Rc::downgrade(viewport);
  store.watch_auto_fit(move |on| {
    if let Some(viewport) = weak.upgrade() {
      viewport.set_auto_fit(on);
    }
  });
  store.follow_outside_fit_changes();
}

/// Applies the work-area scheme at start-up and whenever the setting changes (FR-22); the app's scheme is untouched.
fn follow_work_area(store: &LayoutStore, panels: &Rc<panels::PanelStyle>, viewport: &Rc<Viewport>) {
  store.watch_work_area(glib::clone!(
    #[weak]
    panels,
    #[weak]
    viewport,
    move |scheme| {
      style::set_work_area(scheme);
      let palette = style::current_palette(&adw::StyleManager::default());
      panels.apply(&palette);
      viewport.set_palette(&palette);
    }
  ));
  store.follow_outside_work_area_changes();
}

/// Builds the main window (not yet presented).
/// `real_run` is false for smoke and bench runs: they neither autosave, nor offer recovery, nor touch the recent list.
pub fn build(app: &adw::Application, store: Rc<LayoutStore>, real_run: bool) -> Shell {
  let manual_store = Rc::clone(&store);
  let settings_store = Rc::clone(&store);
  crate::settings_window::follow_grid_precision(&store);
  style::set_work_area(store.work_area());
  let keeper = LayoutKeeper::new(store);
  let layout = keeper.current();

  let panel_style = Rc::new(panels::PanelStyle::new());
  panel_style.install();
  let palette = style::current_palette(&adw::StyleManager::default());
  let viewport = Viewport::new(&palette, layout.mesh_preset.quality());
  set_palette_updates(&panel_style, &viewport);
  follow_auto_fit(&settings_store, &viewport);
  follow_work_area(&settings_store, &panel_style, &viewport);
  keeper.follow_mesh_preset(glib::clone!(
    #[weak]
    viewport,
    move |preset| viewport.set_quality(preset.quality())
  ));

  let session = Session::new();
  drive::follow_rebuilds(&session);
  drive::feed_viewport(&session, &viewport);
  let browser_panel = Browser::new(&session, &viewport.selection());
  let properties_panel = PropertiesPanel::new(&session, &viewport.selection(), &viewport);
  viewport.connect_scene_changed(glib::clone!(
    #[weak]
    properties_panel,
    move || properties_panel.refresh()
  ));
  let measure = MeasureTool::new(&viewport, &session);
  viewport.connect_scene_changed(glib::clone!(
    #[weak]
    measure,
    move || measure.update()
  ));

  let properties = panel_split(layout.properties_width, layout.properties_visible, gtk::PackType::End);
  properties.set_sidebar(Some(&properties_panel.widget));
  properties.set_content(Some(&viewport.widget));
  let browser = panel_split(layout.browser_width, layout.browser_visible, gtk::PackType::Start);
  browser.set_sidebar(Some(&browser_panel.widget));
  browser.set_content(Some(&properties));

  let registry = builtin::registry();
  let recent = gio::Menu::new();
  let header = header::build(app, &create_menu(&registry), &recent);
  let toolbar = adw::ToolbarView::new();
  toolbar.add_top_bar(&header);
  let toasts = adw::ToastOverlay::new();
  let timeline = Timeline::new(&session, &panels::rebuild_status(&session), &toasts);
  toolbar.add_bottom_bar(&timeline.widget);
  toolbar.set_content(Some(&browser));
  toasts.set_child(Some(&toolbar));

  let window = adw::ApplicationWindow::builder()
    .application(app)
    .title(crate::about::APP_NAME)
    .default_width(layout.width)
    .default_height(layout.height)
    .width_request(crate::settings::MIN_WINDOW_WIDTH)
    .height_request(crate::settings::MIN_WINDOW_HEIGHT)
    .maximized(layout.maximized)
    .content(&toasts)
    .build();
  collapse_below(&window, COLLAPSE_PROPERTIES_BELOW, &[&properties]);
  collapse_below(&window, COLLAPSE_BROWSER_BELOW, &[&browser, &properties]);
  add_history_actions(&window, &session);
  let files = header.title_widget().and_downcast::<adw::WindowTitle>().map(|title| {
    let viewport_widget = viewport.widget.clone();
    let thumbnail: Box<dyn Fn() -> Option<Vec<u8>>> =
      Box::new(move || crate::files::thumbnail::render(&viewport_widget));
    Files::install(&window, &session, &toasts, &title, &recent, Some(thumbnail), real_run)
  });
  let transfer = Transfer::install(&window, &session, files.clone(), &viewport.selection(), &toasts);
  let manual = Manual::install(app, &window, manual_store);
  add_parameters_action(&window, &session);
  crate::settings_window::install(&window, &settings_store);
  add_measure_action(&window, &measure);
  let tools = ToolsUi::install(
    app,
    registry,
    &Parts {
      window: &window,
      session: &session,
      viewport: &viewport,
      properties: &properties_panel,
      properties_split: &properties,
      toasts: &toasts,
    },
  );
  let editor = Rc::downgrade(&tools);
  browser_panel.set_editable({
    let editor = editor.clone();
    move |step| editor.upgrade().is_some_and(|tools| tools.can_edit(step))
  });
  timeline.set_editable(move |step| editor.upgrade().is_some_and(|tools| tools.can_edit(step)));
  select_sketch_chips(&timeline, &session, &viewport);
  actions::install(&window, &viewport);
  add_panel_action(&window, &browser, &keeper, BROWSER);
  add_panel_action(&window, &properties, &keeper, PROPERTIES);
  window.connect_close_request(glib::clone!(
    #[strong]
    keeper,
    #[strong]
    files,
    move |window| {
      if files.as_ref().is_some_and(|files| !files.may_close()) {
        return glib::Propagation::Stop;
      }
      save_window_state(window, &keeper);
      glib::Propagation::Proceed
    }
  ));
  Shell {
    window,
    browser,
    properties,
    viewport,
    session,
    browser_panel,
    properties_panel,
    timeline,
    measure,
    tools,
    _panel_style: panel_style,
    keeper,
    files,
    transfer,
    manual,
  }
}
