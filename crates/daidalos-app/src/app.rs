//! Application object: command line, application actions, accelerators and activation.

use crate::settings::LayoutStore;
use crate::viewport::actions;
use crate::{about, shortcuts, smoke, window};
use adw::prelude::*;
use gtk::{gio, glib};
use std::process::ExitCode;
use std::rc::Rc;

/// Application id, also the GSettings schema id and the future desktop file name.
pub const APP_ID: &str = crate::settings::SCHEMA_ID;

/// Command line options of Daidalos itself; everything else goes to GTK.
#[derive(Debug, PartialEq, Eq)]
pub struct Options {
  pub smoke: bool,
  /// `--demo <name>`: show a demo document built in code (see `viewport::demo`).
  pub demo: Option<String>,
  pub rest: Vec<String>,
}

/// Splits `--smoke` and `--demo <name>` (or `--demo=<name>`) from the arguments. There is deliberately no
/// environment variable for them.
pub fn parse_options(args: impl IntoIterator<Item = String>) -> Options {
  let mut options = Options {
    smoke: false,
    demo: None,
    rest: Vec::new(),
  };
  let mut args = args.into_iter();
  while let Some(arg) = args.next() {
    match arg.as_str() {
      "--smoke" => options.smoke = true,
      "--demo" => options.demo = args.next(),
      _ => match arg.strip_prefix("--demo=") {
        Some(name) => options.demo = Some(name.to_string()),
        None => options.rest.push(arg),
      },
    }
  }
  options
}

const ACCELERATORS: [(&str, &[&str]); 11] = [
  ("app.quit", &["<Primary>q"]),
  ("win.toggle-browser", &["F9"]),
  ("win.toggle-properties", &["<Shift>F9"]),
  ("win.new", &["<Primary>n"]),
  ("win.open", &["<Primary>o"]),
  ("win.save", &["<Primary>s"]),
  ("win.undo", &["<Primary>z"]),
  ("win.redo", &["<Primary><Shift>z"]),
  ("win.measure", &["<Primary>m"]),
  ("app.preferences", &["<Primary>comma"]),
  ("app.shortcuts", &["<Primary>question"]),
];

/// The application's resources (its icons) are part of the binary; the icon theme looks into them.
const RESOURCE_PREFIX: &str = "/io/github/Wyrmaster/Daidalos";

fn register_icons() {
  let bytes = glib::Bytes::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/daidalos.gresource")));
  match gio::Resource::from_data(&bytes) {
    Ok(resource) => gio::resources_register(&resource),
    Err(error) => eprintln!("daidalos: the built-in resources are damaged: {error}"),
  }
  if let Some(display) = gtk::gdk::Display::default() {
    gtk::IconTheme::for_display(&display).add_resource_path(&format!("{RESOURCE_PREFIX}/icons"));
  }
}

fn add_app_actions(app: &adw::Application) {
  register_icons();
  let quit = gio::SimpleAction::new("quit", None);
  quit.connect_activate(glib::clone!(
    #[weak]
    app,
    move |_, _| app.quit()
  ));
  let about = gio::SimpleAction::new("about", None);
  about.connect_activate(glib::clone!(
    #[weak]
    app,
    move |_, _| about::build().present(app.active_window().as_ref())
  ));
  let shortcuts = gio::SimpleAction::new("shortcuts", None);
  shortcuts.connect_activate(glib::clone!(
    #[weak]
    app,
    move |_, _| shortcuts::build().present(app.active_window().as_ref())
  ));
  app.add_action(&shortcuts);
  let preferences = gio::SimpleAction::new("preferences", None);
  preferences.set_enabled(false);
  app.add_action(&quit);
  app.add_action(&about);
  app.add_action(&preferences);
  for (action, keys) in ACCELERATORS {
    app.set_accels_for_action(action, keys);
  }
  actions::set_accelerators(app);
}

fn activate(app: &adw::Application, smoke_run: bool, demo: Option<&str>) {
  if let Some(window) = app.active_window() {
    window.present();
    return;
  }
  let store = Rc::new(LayoutStore::open(smoke_run));
  let shell = window::build(app, store);
  shell.window.present();
  if let Some(name) = demo {
    crate::session::drive::load_demo(&shell.session, name);
  }
  if smoke_run {
    smoke::start(app, shell);
  }
}

/// Exit code of a smoke run that could not open a display; the integration test treats it as "skipped".
pub const EXIT_NO_DISPLAY: u8 = 77;

/// Runs the application and returns the process exit code.
pub fn run() -> ExitCode {
  let options = parse_options(std::env::args());
  if options.smoke && adw::init().is_err() {
    println!("smoke: SKIPPED (no display)");
    return ExitCode::from(EXIT_NO_DISPLAY);
  }
  // A smoke run must neither forward to a running Daidalos nor be swallowed by one.
  let flags = if options.smoke {
    gio::ApplicationFlags::NON_UNIQUE
  } else {
    gio::ApplicationFlags::default()
  };
  let app = adw::Application::builder().application_id(APP_ID).flags(flags).build();
  glib::set_application_name(about::APP_NAME);
  app.connect_startup(add_app_actions);
  let smoke_run = options.smoke;
  let demo = options.demo;
  app.connect_activate(move |app| activate(app, smoke_run, demo.as_deref()));
  let code = app.run_with_args(&options.rest);
  if smoke_run {
    smoke::exit_code(code)
  } else {
    ExitCode::from(code.get())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| arg.to_string()).collect()
  }

  #[test]
  fn smoke_flag_is_removed_from_the_arguments() {
    let options = parse_options(args(&["daidalos", "--smoke", "--gapplication-service"]));
    assert!(options.smoke);
    assert_eq!(options.rest, args(&["daidalos", "--gapplication-service"]));
  }

  #[test]
  fn demo_takes_a_name_in_both_spellings_and_is_removed() {
    let options = parse_options(args(&["daidalos", "--demo", "bracket", "--foo"]));
    assert_eq!(options.demo.as_deref(), Some("bracket"));
    assert_eq!(options.rest, args(&["daidalos", "--foo"]));
    assert_eq!(
      parse_options(args(&["daidalos", "--demo=bracket"])).demo.as_deref(),
      Some("bracket")
    );
    assert_eq!(parse_options(args(&["daidalos", "--demo"])).demo, None);
  }

  #[test]
  fn smoke_is_off_without_the_flag() {
    assert!(!parse_options(args(&["daidalos"])).smoke);
  }
}
