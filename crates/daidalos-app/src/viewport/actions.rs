//! Window actions of the viewport (`win.view-*`, `win.shading`, `win.show-*`) and the View menu that lists them.

use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use super::camera::{OrbitMode, Projection};
use super::pose::StandardView;
use super::scene::{DisplayOptions, ShadingMode};
use super::selection::PickFilter;
use super::widget::Viewport;

/// A switch of a display option: action name, menu label and how to read and write it.
struct Toggle {
  action: &'static str,
  label: &'static str,
  get: fn(&DisplayOptions) -> bool,
  set: fn(&mut DisplayOptions, bool),
}

const TOGGLES: [Toggle; 3] = [
  Toggle {
    action: "show-grid",
    label: "_Grid",
    get: |options| options.grid,
    set: |options, value| options.grid = value,
  },
  Toggle {
    action: "show-planes",
    label: "Origin _Planes",
    get: |options| options.planes,
    set: |options, value| options.planes = value,
  },
  Toggle {
    action: "show-axes",
    label: "Origin _Axes",
    get: |options| options.axes,
    set: |options, value| options.axes = value,
  },
];

/// Application accelerators of the view actions. They all need a modifier, so they never take a key from a text entry.
pub const ACCELERATORS: [(&str, &[&str]); 13] = [
  ("win.view-fit", &["<Primary>Home"]),
  ("win.view-fit-selection", &["<Primary><Shift>Home"]),
  ("win.view-front", &["<Alt>1"]),
  ("win.view-back", &["<Alt>2"]),
  ("win.view-right", &["<Alt>3"]),
  ("win.view-left", &["<Alt>4"]),
  ("win.view-top", &["<Alt>5"]),
  ("win.view-bottom", &["<Alt>6"]),
  ("win.view-isometric", &["<Alt>7"]),
  ("win.view-ortho", &["<Alt>8"]),
  ("win.view-trackball", &["<Alt>9"]),
  ("win.show-grid", &["<Alt>g"]),
  ("win.show-axes", &["<Alt>a"]),
];

/// Plain keys that only work while the viewport has the focus (a shortcut controller on the area), so a future text
/// entry keeps them. The numpad follows Blender: 1 front, 3 right, 7 top, with Ctrl the opposite side.
pub const VIEWPORT_KEYS: [(&str, &[&str]); 11] = [
  ("win.view-fit", &["Home"]),
  ("win.view-fit-selection", &["KP_Decimal", "<Shift>Home"]),
  ("win.view-front", &["KP_1"]),
  ("win.view-back", &["<Primary>KP_1"]),
  ("win.view-right", &["KP_3"]),
  ("win.view-left", &["<Primary>KP_3"]),
  ("win.view-top", &["KP_7"]),
  ("win.view-bottom", &["<Primary>KP_7"]),
  ("win.view-isometric", &["KP_0"]),
  ("win.view-ortho", &["KP_5"]),
  ("win.measure", &["m"]),
];

/// Adds the focus-local shortcuts of `VIEWPORT_KEYS` to the area.
pub fn attach_keys(area: &impl IsA<gtk::Widget>) {
  let controller = gtk::ShortcutController::new();
  controller.set_scope(gtk::ShortcutScope::Local);
  for (action, keys) in VIEWPORT_KEYS {
    for key in keys {
      let shortcut = gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string(key),
        Some(gtk::NamedAction::new(action)),
      );
      controller.add_shortcut(shortcut);
    }
  }
  area.add_controller(controller);
}

fn simple(window: &adw::ApplicationWindow, name: &str, run: impl Fn() + 'static) {
  let action = gio::SimpleAction::new(name, None);
  action.connect_activate(move |_, _| run());
  window.add_action(&action);
}

/// A boolean action whose state is the switch; `apply` receives the new value.
fn switch(window: &adw::ApplicationWindow, name: &str, initial: bool, apply: impl Fn(bool) + 'static) {
  let action = gio::SimpleAction::new_stateful(name, None, &initial.to_variant());
  action.connect_change_state(move |action, value| {
    if let Some(on) = value.and_then(|value| value.get::<bool>()) {
      apply(on);
      action.set_state(&on.to_variant());
    }
  });
  window.add_action(&action);
}

fn add_view_actions(window: &adw::ApplicationWindow, viewport: &Rc<Viewport>) {
  for view in StandardView::ALL {
    let viewport = Rc::clone(viewport);
    simple(window, view.action(), move || viewport.show_view(view, true));
  }
  let fit = Rc::clone(viewport);
  simple(window, "view-fit", move || fit.fit_all(true));
  let fit_selection = Rc::clone(viewport);
  simple(window, "view-fit-selection", move || fit_selection.fit_selection(true));
  let ortho = Rc::clone(viewport);
  let camera = viewport.camera();
  switch(
    window,
    "view-ortho",
    camera.projection() == Projection::Orthographic,
    move |on| {
      ortho.set_projection(if on {
        Projection::Orthographic
      } else {
        Projection::Perspective
      });
    },
  );
  let trackball = Rc::clone(viewport);
  switch(
    window,
    "view-trackball",
    camera.orbit_mode() == OrbitMode::Trackball,
    move |on| {
      trackball.set_orbit_mode(if on { OrbitMode::Trackball } else { OrbitMode::Turntable });
    },
  );
}

fn add_display_actions(window: &adw::ApplicationWindow, viewport: &Rc<Viewport>) {
  for toggle in TOGGLES {
    let target = Rc::clone(viewport);
    let initial = (toggle.get)(&viewport.options());
    switch(window, toggle.action, initial, move |on| {
      target.set_option(|options| (toggle.set)(options, on))
    });
  }
  let target = Rc::clone(viewport);
  let shading = gio::SimpleAction::new_stateful(
    "shading",
    Some(gtk::glib::VariantTy::STRING),
    &viewport.options().shading.as_str().to_variant(),
  );
  shading.connect_change_state(move |action, value| {
    let mode = value.and_then(|value| value.str().and_then(ShadingMode::parse));
    if let (Some(mode), Some(value)) = (mode, value) {
      target.set_shading(mode);
      action.set_state(value);
    }
  });
  window.add_action(&shading);
}

/// `win.select-filter` (what a click picks), `win.select-all` and `win.select-none`.
fn add_selection_actions(window: &adw::ApplicationWindow, viewport: &Rc<Viewport>) {
  let target = Rc::clone(viewport);
  let filter = gio::SimpleAction::new_stateful(
    "select-filter",
    Some(gtk::glib::VariantTy::STRING),
    &viewport.pick_filter().as_str().to_variant(),
  );
  filter.connect_change_state(move |action, value| {
    let parsed = value.and_then(|value| value.str().and_then(PickFilter::parse));
    if let (Some(parsed), Some(value)) = (parsed, value) {
      target.set_pick_filter(parsed);
      action.set_state(value);
    }
  });
  window.add_action(&filter);
  let all = Rc::clone(viewport);
  simple(window, "select-all", move || all.select_all_bodies());
  let none = Rc::clone(viewport);
  simple(window, "select-none", move || {
    none.clear_selection();
  });
}

/// Adds every viewport action to the window.
pub fn install(window: &adw::ApplicationWindow, viewport: &Rc<Viewport>) {
  add_view_actions(window, viewport);
  add_display_actions(window, viewport);
  add_selection_actions(window, viewport);
}

/// Registers the accelerators of the view actions.
pub fn set_accelerators(app: &adw::Application) {
  for (action, keys) in ACCELERATORS {
    app.set_accels_for_action(action, keys);
  }
}

/// The View menu of the header bar.
pub fn view_menu() -> gio::Menu {
  let menu = gio::Menu::new();
  let views = gio::Menu::new();
  for view in StandardView::ALL {
    views.append(Some(view.label()), Some(&format!("win.{}", view.action())));
  }
  menu.append_section(Some("Standard Views"), &views);
  let camera = gio::Menu::new();
  camera.append(Some("_Zoom to Fit"), Some("win.view-fit"));
  camera.append(Some("Zoom to _Selection"), Some("win.view-fit-selection"));
  camera.append(Some("_Orthographic"), Some("win.view-ortho"));
  camera.append(Some("_Trackball Orbit"), Some("win.view-trackball"));
  menu.append_section(Some("Camera"), &camera);
  let shading = gio::Menu::new();
  for mode in ShadingMode::ALL {
    shading.append(Some(mode.label()), Some(&format!("win.shading::{}", mode.as_str())));
  }
  menu.append_section(Some("Display"), &shading);
  let select = gio::Menu::new();
  for filter in PickFilter::ALL {
    select.append(
      Some(filter.label()),
      Some(&format!("win.select-filter::{}", filter.as_str())),
    );
  }
  select.append(Some("Select _All Bodies"), Some("win.select-all"));
  select.append(Some("_Clear Selection"), Some("win.select-none"));
  menu.append_section(Some("Select"), &select);
  let tools = gio::Menu::new();
  tools.append(Some("_Measure"), Some("win.measure"));
  tools.append(Some("Sketch C_onstraints"), Some("win.sketch-constraints"));
  menu.append_section(Some("Tools"), &tools);
  let show = gio::Menu::new();
  for toggle in &TOGGLES {
    show.append(Some(toggle.label), Some(&format!("win.{}", toggle.action)));
  }
  menu.append_section(None, &show);
  menu
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_standard_view_has_an_accelerator_and_no_key_is_used_twice() {
    let mut keys = std::collections::HashSet::new();
    for view in StandardView::ALL {
      let name = format!("win.{}", view.action());
      assert!(ACCELERATORS.iter().any(|(action, _)| *action == name), "{name}");
    }
    for (_, list) in ACCELERATORS.iter().chain(VIEWPORT_KEYS.iter()) {
      for key in *list {
        assert!(keys.insert(*key), "{key} is used twice");
      }
    }
  }

  #[test]
  fn application_accelerators_always_have_a_modifier() {
    for (_, list) in ACCELERATORS {
      assert!(list.iter().all(|key| key.starts_with('<')), "{list:?}");
    }
  }

  #[test]
  fn toggles_read_and_write_their_option() {
    let mut options = DisplayOptions::default();
    for toggle in &TOGGLES {
      (toggle.set)(&mut options, false);
      assert!(!(toggle.get)(&options), "{}", toggle.action);
    }
    assert!(!options.grid && !options.planes && !options.axes);
  }
}
