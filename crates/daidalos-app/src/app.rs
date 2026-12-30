//! Application object: command line, application actions, accelerators and activation.

use crate::bench::{self, BenchOptions};
use crate::settings::LayoutStore;
use crate::smoke_launch;
use crate::viewport::actions;
use crate::workers;
use crate::{about, screenshots, shortcuts, smoke, window};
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
  /// `--smoke-part <name>`: only that part of the smoke run (implies `--smoke`); see `smoke::Part`.
  pub smoke_part: Option<String>,
  /// `--smoke-launch`: the window as `activate()` leaves it, driven only through its actions (implies `--smoke`).
  pub smoke_launch: bool,
  /// `--version`: print `major.minor.patch` and exit (AC-9.3).
  pub version: bool,
  /// `--demo <name>`: show a demo document built in code (see `viewport::demo`).
  pub demo: Option<String>,
  /// `--bench [--bench-frames <n>] [--bench-json <file>]`: the performance benchmark on the `heavy` demo (T-33).
  pub bench: Option<BenchOptions>,
  /// `--screenshots <dir>`: render the application's own widgets to PNG files for the manual and exit (T-58).
  pub screenshots: Option<std::path::PathBuf>,
  /// `--screenshots` was given without a directory.
  pub screenshots_without_dir: bool,
  pub rest: Vec<String>,
}

/// Applies one of the `--bench*` options (the value of `--bench-frames` and `--bench-json` is the next argument).
fn take_bench_option(options: &mut Options, name: &str, args: &mut impl Iterator<Item = String>) {
  let bench = options.bench.get_or_insert_with(BenchOptions::default);
  match name {
    "--bench-frames" => {
      let frames = args
        .next()
        .and_then(|text| text.parse().ok())
        .filter(|frames| *frames > 0);
      if frames.is_none() {
        eprintln!(
          "daidalos: --bench-frames needs a positive number; using {}",
          bench::DEFAULT_FRAMES
        );
      }
      bench.frames = frames.unwrap_or(bench::DEFAULT_FRAMES);
    }
    "--bench-json" => {
      bench.json = args.next().map(Into::into);
      if bench.json.is_none() {
        eprintln!("daidalos: --bench-json needs a file name; no JSON is written");
      }
    }
    _ => {}
  }
}

/// Applies `--screenshots <dir>` or one of the `--bench*` options.
fn take_run_option(options: &mut Options, name: &str, args: &mut impl Iterator<Item = String>) {
  if name == "--screenshots" {
    match args.next() {
      Some(dir) => options.screenshots = Some(dir.into()),
      None => options.screenshots_without_dir = true,
    }
  } else {
    take_bench_option(options, name, args);
  }
}

/// Splits `--smoke`, `--bench` and `--demo <name>` (or `--demo=<name>`) from the arguments. There is deliberately no
/// environment variable for them.
pub fn parse_options(args: impl IntoIterator<Item = String>) -> Options {
  let mut options = Options {
    smoke: false,
    smoke_part: None,
    smoke_launch: false,
    version: false,
    demo: None,
    bench: None,
    screenshots: None,
    screenshots_without_dir: false,
    rest: Vec::new(),
  };
  let mut args = args.into_iter();
  while let Some(arg) = args.next() {
    match arg.as_str() {
      "--smoke" => options.smoke = true,
      "--smoke-launch" => {
        options.smoke = true;
        options.smoke_launch = true;
      }
      "--smoke-part" => {
        options.smoke = true;
        options.smoke_part = args.next();
      }
      "--version" => options.version = true,
      "--demo" => options.demo = args.next(),
      "--bench" | "--bench-frames" | "--bench-json" | "--screenshots" => {
        take_run_option(&mut options, &arg, &mut args);
      }
      _ => match arg.strip_prefix("--demo=") {
        Some(name) => options.demo = Some(name.to_string()),
        None => options.rest.push(arg),
      },
    }
  }
  options
}

pub const ACCELERATORS: [(&str, &[&str]); 16] = [
  ("app.quit", &["<Primary>q"]),
  ("win.new", &["<Primary>n"]),
  ("win.open", &["<Primary>o"]),
  ("win.save", &["<Primary>s"]),
  ("win.save-as", &["<Primary><Shift>s"]),
  ("win.import", &["<Primary>i"]),
  ("win.export", &["<Primary>e"]),
  ("win.toggle-browser", &["F9"]),
  ("win.toggle-properties", &["<Shift>F9"]),
  ("win.undo", &["<Primary>z"]),
  ("win.redo", &["<Primary><Shift>z"]),
  ("win.parameters", &["<Primary><Alt>r"]),
  ("win.measure", &["<Primary>m"]),
  ("win.settings", &["<Primary>comma"]),
  ("app.shortcuts", &["<Primary>question"]),
  ("app.help", &[crate::manual::ACCELERATOR]),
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
    // Closing the windows (not `quit`) lets each one ask about unsaved changes.
    move |_, _| app.windows().iter().for_each(|window| window.close())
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
    move |_, _| {
      let window = shortcuts::build();
      window.set_transient_for(app.active_window().as_ref());
      window.present();
    }
  ));
  app.add_action(&shortcuts);
  app.add_action(&quit);
  app.add_action(&about);
  for (action, keys) in ACCELERATORS {
    app.set_accels_for_action(action, keys);
  }
  actions::set_accelerators(app);
}

/// What this run is for, besides showing a window.
struct Launch {
  smoke: bool,
  smoke_part: Option<String>,
  smoke_launch: bool,
  bench: Option<BenchOptions>,
  demo: Option<String>,
  screenshots: Option<std::path::PathBuf>,
}

/// The launch audit reads the log from the first message on, so the writer is installed before the window exists.
fn watch_launch_warnings(launch: &Launch) {
  if launch.smoke_launch {
    smoke_launch::watch_size_warnings();
  }
}

fn activate(app: &adw::Application, launch: &Launch) {
  if let Some(window) = app.active_window() {
    window.present();
    return;
  }
  let scripted = launch.smoke || launch.bench.is_some() || launch.screenshots.is_some();
  let store = Rc::new(LayoutStore::open(scripted));
  watch_launch_warnings(launch);
  let shell = window::build(app, store, !scripted);
  if launch.screenshots.is_some() {
    screenshots::fix_size(&shell.window);
  }
  shell.window.present();
  let demo = launch.demo.as_deref().or(launch.bench.as_ref().map(|_| "heavy"));
  if let Some(name) = demo {
    crate::session::drive::load_demo(&shell.session, name);
  }
  if let Some(options) = &launch.bench {
    bench::start(app, shell, options.clone());
  } else if let Some(dir) = &launch.screenshots {
    screenshots::start(app, shell, dir.clone());
  } else if launch.smoke_launch {
    // The audit reads the window through weak handles only; `keep_alive` is the normal launch's only strong holder.
    let probe = smoke_launch::Probe::of(&shell);
    keep_alive(shell);
    smoke_launch::start(app, probe);
  } else if launch.smoke {
    smoke::start(app, shell, launch.smoke_part.as_deref());
  } else {
    keep_alive(shell);
  }
}

/// Keeps the shell (and with it the tool UI, whose actions only hold weak references) alive until its window is
/// destroyed; without this every `win.tool-*` action does nothing once `activate` has returned.
fn keep_alive(shell: window::Shell) {
  let window = shell.window.clone();
  window.connect_destroy(move |_| {
    let _alive = &shell;
  });
}

/// The name of the scripted run that was asked for.
fn scripted_name(options: &Options) -> &'static str {
  if options.smoke {
    "smoke"
  } else if options.screenshots.is_some() {
    "screenshots"
  } else {
    "bench"
  }
}

/// Exit code of a smoke run that could not open a display; the integration test treats it as "skipped".
pub const EXIT_NO_DISPLAY: u8 = 77;

/// Runs the application and returns the process exit code.
pub fn run() -> ExitCode {
  let options = parse_options(std::env::args());
  if options.version {
    println!("{} {}", about::APP_NAME.to_lowercase(), about::app_version());
    return ExitCode::SUCCESS;
  }
  if options.screenshots_without_dir {
    eprintln!("daidalos: --screenshots needs a directory for the images");
    return ExitCode::from(2);
  }
  let scripted = options.smoke || options.bench.is_some() || options.screenshots.is_some();
  if scripted && adw::init().is_err() {
    println!("{}: SKIPPED (no display)", scripted_name(&options));
    return ExitCode::from(EXIT_NO_DISPLAY);
  }
  // A smoke or bench run must neither forward to a running Daidalos nor be swallowed by one.
  let flags = if scripted {
    gio::ApplicationFlags::NON_UNIQUE
  } else {
    gio::ApplicationFlags::default()
  };
  let app = adw::Application::builder().application_id(APP_ID).flags(flags).build();
  glib::set_application_name(about::APP_NAME);
  app.connect_startup(add_app_actions);
  let launch = Launch {
    smoke: options.smoke,
    smoke_part: options.smoke_part,
    smoke_launch: options.smoke_launch,
    bench: options.bench,
    demo: options.demo,
    screenshots: options.screenshots,
  };
  app.connect_activate(move |app| activate(app, &launch));
  let code = app.run_with_args(&options.rest);
  // No worker may still be inside the kernel when the process ends (T-52).
  workers::shutdown();
  if scripted {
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
  fn smoke_part_takes_a_name_and_implies_smoke() {
    let options = parse_options(args(&["daidalos", "--smoke-part", "tools"]));
    assert!(options.smoke);
    assert_eq!(options.smoke_part.as_deref(), Some("tools"));
    assert_eq!(options.rest, args(&["daidalos"]));
    assert_eq!(parse_options(args(&["daidalos", "--smoke"])).smoke_part, None);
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
  fn bench_takes_frames_and_a_json_file_and_is_removed() {
    let options = parse_options(args(&[
      "daidalos",
      "--bench",
      "--bench-frames",
      "50",
      "--bench-json",
      "out.json",
      "-x",
    ]));
    let bench = options.bench.unwrap();
    assert_eq!((bench.frames, bench.json), (50, Some("out.json".into())));
    assert_eq!(options.rest, args(&["daidalos", "-x"]));
    assert_eq!(
      parse_options(args(&["daidalos", "--bench"])).bench.unwrap().frames,
      bench::DEFAULT_FRAMES
    );
    assert!(parse_options(args(&["daidalos"])).bench.is_none());
  }

  #[test]
  fn screenshots_takes_a_directory_in_every_run() {
    let options = parse_options(args(&["daidalos", "--screenshots", "out", "-x"]));
    assert_eq!(options.screenshots, Some("out".into()));
    assert_eq!(options.rest, args(&["daidalos", "-x"]));
    assert!(!options.screenshots_without_dir);
    let missing = parse_options(args(&["daidalos", "--screenshots"]));
    assert!(missing.screenshots.is_none() && missing.screenshots_without_dir);
    assert!(parse_options(args(&["daidalos"])).screenshots.is_none());
  }

  #[test]
  fn version_flag_is_recognised() {
    assert!(parse_options(args(&["daidalos", "--version"])).version);
    assert!(!parse_options(args(&["daidalos"])).version);
  }

  #[test]
  fn smoke_is_off_without_the_flag() {
    assert!(!parse_options(args(&["daidalos"])).smoke);
  }
}
