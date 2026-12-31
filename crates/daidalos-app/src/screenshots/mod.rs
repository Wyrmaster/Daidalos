//! The screenshot generator (T-58, `daidalos --screenshots <dir>`): renders the application's own widget tree offscreen to PNG
//! files for the manual (FR-11).
//!
//! HARD RULE (AC-11.13): the desktop and the screen are never captured. This module only asks GTK to render the widget tree
//! of the application's own window (`WidgetPaintable` and the window's `GskRenderer`, as `files/thumbnail.rs` does for the
//! viewport). There is no screenshot portal, no X root capture and no external screenshot tool, here or anywhere else in
//! the repository; `guard.rs` checks that.
//!
//! The states to show are one table, [`SHOTS`]; the manual's image references are compared with it by a test (AC-11.16).

#[cfg(test)]
mod guard;
mod png;
mod render;
mod scenes;
mod tools;

use crate::smoke::{Report, SmokeReport, mark_failed};
use crate::window::Shell;
use adw::prelude::*;
use gtk::glib;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// The fixed size of the window in pixels (scale 1) and the colour scheme of every image.
pub const WINDOW_SIZE: (i32, i32) = (1280, 800);

/// Gives the window its fixed content size before it is shown: the content asks for [`WINDOW_SIZE`] and the default size is
/// tiny, so every window manager (and none) gives it exactly that size (the window stays resizable: libadwaita shows
/// dialogs of a non-resizable window as separate windows, which the images could not show), with or without a shadow around it.
pub fn fix_size(window: &adw::ApplicationWindow) {
  if let Some(content) = window.content() {
    content.set_size_request(WINDOW_SIZE.0, WINDOW_SIZE.1);
  }
  window.set_default_size(WINDOW_SIZE.0, WINDOW_SIZE.1);
}

/// The usual size of an image as a fraction of the window: the manual shows its images at about this width anyway, and
/// they stay within the budget below. A view with the origin planes and the grid in it needs [`SMALL`] for that.
const NORMAL: f64 = 0.75;
const SMALL: f64 = 0.6;

/// One image of the manual may be this big (AC-11.15)...
pub const MAX_IMAGE_BYTES: usize = 150 * 1024;
/// ...and all images together this big.
pub const MAX_TOTAL_BYTES: usize = 4 * 1024 * 1024;

/// The part of the window that an image shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
  /// The whole window.
  Window,
  /// The browser panel on the left, in the full height of the window.
  Browser,
  /// The 3D view with the properties panel and the dialogs, without the browser.
  Workspace,
  /// The timeline at the bottom of the window.
  Timeline,
  /// The open popover of the Create/Edit menu (a surface of its own, rendered from its widget tree).
  Menu,
}

/// The states the application is driven into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
  EmptyDocument,
  SketchConstraints,
  SizeBoxes,
  Extrude,
  Fillet,
  Timeline,
  Parameters,
  Export,
  Import,
  Measure,
  Browser,
  NewSketch,
  CreateMenu,
  Properties,
  Revolve,
  Sweep,
  Loft,
  Combine,
  Chamfer,
  Shell,
  Hole,
  Draft,
  Mirror,
  Pattern,
  Move,
  Scale,
  Plane,
  Axis,
  Settings,
  EditBar,
  Groups,
  ScaleAxes,
  HandlesMove,
  HandlesRotate,
  HandlesLocked,
  PickPlane,
  Shortcuts,
}

/// One image: the state, the area and the file name (without `.png`).
pub struct Shot {
  pub scene: Scene,
  pub area: Area,
  /// The size of the image as a fraction of the area in the window.
  pub scale: f64,
  pub name: &'static str,
}

/// All images of the manual, in the order they are made. The names are the file names under `docs/manual/images/`.
pub const SHOTS: [Shot; 37] = [
  Shot {
    scene: Scene::EmptyDocument,
    area: Area::Window,
    scale: SMALL,
    name: "empty-document",
  },
  Shot {
    scene: Scene::SketchConstraints,
    area: Area::Window,
    scale: NORMAL,
    name: "sketch-constraints",
  },
  Shot {
    scene: Scene::SizeBoxes,
    area: Area::Window,
    scale: NORMAL,
    name: "sketch-size-boxes",
  },
  Shot {
    scene: Scene::Extrude,
    area: Area::Window,
    scale: SMALL,
    name: "extrude-dialog",
  },
  Shot {
    scene: Scene::Fillet,
    area: Area::Workspace,
    scale: SMALL,
    name: "fillet-dialog",
  },
  Shot {
    scene: Scene::Timeline,
    area: Area::Timeline,
    scale: NORMAL,
    name: "timeline",
  },
  Shot {
    scene: Scene::Parameters,
    area: Area::Window,
    scale: NORMAL,
    name: "parameters-dialog",
  },
  Shot {
    scene: Scene::Export,
    area: Area::Window,
    scale: SMALL,
    name: "export-dialog",
  },
  Shot {
    scene: Scene::Import,
    area: Area::Window,
    scale: SMALL,
    name: "import-dialog",
  },
  Shot {
    scene: Scene::Measure,
    area: Area::Window,
    scale: SMALL,
    name: "measure-card",
  },
  Shot {
    scene: Scene::Browser,
    area: Area::Browser,
    scale: NORMAL,
    name: "browser",
  },
  Shot {
    scene: Scene::NewSketch,
    area: Area::Window,
    scale: SMALL,
    name: "new-sketch",
  },
  Shot {
    scene: Scene::CreateMenu,
    area: Area::Menu,
    scale: 1.0,
    name: "create-menu",
  },
  Shot {
    scene: Scene::Properties,
    area: Area::Workspace,
    scale: SMALL,
    name: "properties-panel",
  },
  Shot {
    scene: Scene::Revolve,
    area: Area::Workspace,
    scale: SMALL,
    name: "revolve-dialog",
  },
  Shot {
    scene: Scene::Sweep,
    area: Area::Workspace,
    scale: SMALL,
    name: "sweep-dialog",
  },
  Shot {
    scene: Scene::Loft,
    area: Area::Workspace,
    scale: SMALL,
    name: "loft-dialog",
  },
  Shot {
    scene: Scene::Combine,
    area: Area::Workspace,
    scale: SMALL,
    name: "combine-dialog",
  },
  Shot {
    scene: Scene::Chamfer,
    area: Area::Workspace,
    scale: SMALL,
    name: "chamfer-dialog",
  },
  Shot {
    scene: Scene::Shell,
    area: Area::Workspace,
    scale: SMALL,
    name: "shell-dialog",
  },
  Shot {
    scene: Scene::Hole,
    area: Area::Workspace,
    scale: SMALL,
    name: "hole-dialog",
  },
  Shot {
    scene: Scene::Draft,
    area: Area::Workspace,
    scale: SMALL,
    name: "draft-dialog",
  },
  Shot {
    scene: Scene::Mirror,
    area: Area::Workspace,
    scale: SMALL,
    name: "mirror-dialog",
  },
  Shot {
    scene: Scene::Pattern,
    area: Area::Workspace,
    scale: SMALL,
    name: "pattern-dialog",
  },
  Shot {
    scene: Scene::Move,
    area: Area::Workspace,
    scale: SMALL,
    name: "move-dialog",
  },
  Shot {
    scene: Scene::Scale,
    area: Area::Workspace,
    scale: SMALL,
    name: "scale-dialog",
  },
  Shot {
    scene: Scene::Plane,
    area: Area::Workspace,
    scale: SMALL,
    name: "plane-dialog",
  },
  Shot {
    scene: Scene::Axis,
    area: Area::Workspace,
    scale: SMALL,
    name: "axis-dialog",
  },
  Shot {
    scene: Scene::Settings,
    area: Area::Window,
    scale: SMALL,
    name: "settings-window",
  },
  Shot {
    scene: Scene::EditBar,
    area: Area::Window,
    scale: SMALL,
    name: "create-edit-bar",
  },
  Shot {
    scene: Scene::Groups,
    area: Area::Browser,
    scale: NORMAL,
    name: "browser-groups",
  },
  Shot {
    scene: Scene::ScaleAxes,
    area: Area::Workspace,
    scale: SMALL,
    name: "scale-axes-dialog",
  },
  Shot {
    scene: Scene::HandlesMove,
    area: Area::Workspace,
    scale: SMALL,
    name: "handles-move",
  },
  Shot {
    scene: Scene::HandlesRotate,
    area: Area::Workspace,
    scale: SMALL,
    name: "handles-rotate",
  },
  Shot {
    scene: Scene::HandlesLocked,
    area: Area::Workspace,
    scale: SMALL,
    name: "handles-locked",
  },
  Shot {
    scene: Scene::PickPlane,
    area: Area::Workspace,
    scale: SMALL,
    name: "pick-origin-plane",
  },
  Shot {
    scene: Scene::Shortcuts,
    area: Area::Window,
    scale: SMALL,
    name: "settings-shortcuts",
  },
];

/// The file name of an image under `docs/manual/images/`.
pub fn file_name(name: &str) -> String {
  format!("{name}.png")
}

/// The manual's reference to an image (`images/<name>.png`).
#[cfg(test)]
pub fn reference(name: &str) -> String {
  format!("images/{}", file_name(name))
}

/// A single run is killed after this long (seconds); there is no user to wait for it.
const WATCHDOG: Duration = Duration::from_secs(600);

fn write(dir: &Path, name: &str, png: &[u8]) -> Result<(), String> {
  std::fs::create_dir_all(dir)
    .and_then(|()| std::fs::write(dir.join(file_name(name)), png))
    .map_err(|error| error.to_string())
}

/// Makes one image: drives the state, renders the area, writes the file.
/// The first earlier image with the same bytes (a state that was not reached gives the plain window again).
fn identical(seen: &[(&'static str, Vec<u8>)], png: &[u8]) -> Option<&'static str> {
  seen.iter().find(|(_, other)| other == png).map(|(name, _)| *name)
}

/// The scenes that show an `adw::Dialog` over the window.
const fn needs_dialog(scene: Scene) -> bool {
  matches!(
    scene,
    Scene::Parameters | Scene::Export | Scene::Import | Scene::Settings | Scene::Shortcuts
  )
}

async fn make(
  shell: &Shell,
  dir: &Path,
  shot: &Shot,
  seen: &mut Vec<(&'static str, Vec<u8>)>,
) -> Result<usize, String> {
  scenes::enter(shell, shot.scene).await?;
  render::settle().await;
  let dialog_missing = needs_dialog(shot.scene) && shell.window.visible_dialog().is_none();
  let png = render::capture(shell, shot).await;
  scenes::leave(shell, shot.scene).await;
  if dialog_missing {
    return Err("the dialog is not shown over the window".to_string());
  }
  let png = png?;
  if let Some(first) = identical(seen, &png) {
    return Err(format!(
      "the image is byte-identical to {first}: a state was not reached"
    ));
  }
  seen.push((shot.name, png.clone()));
  write(dir, shot.name, &png)?;
  if png.len() > MAX_IMAGE_BYTES {
    return Err(format!(
      "{} is {} KB, over the budget of {} KB; reduce its area in SHOTS",
      file_name(shot.name),
      png.len() / 1024,
      MAX_IMAGE_BYTES / 1024
    ));
  }
  Ok(png.len())
}

#[cfg(test)]
mod identical_tests {
  use super::identical;

  #[test]
  fn an_image_equal_to_an_earlier_one_is_found() {
    let seen = vec![("a", vec![1, 2]), ("b", vec![3])];
    assert_eq!(identical(&seen, &[3]), Some("b"));
    assert_eq!(identical(&seen, &[4]), None);
  }
}

async fn run(shell: Rc<Shell>, dir: PathBuf, report: Report) {
  if let Err(problem) = render::prepare(&shell).await {
    report.borrow_mut().check(&format!("screenshots: {problem}"), false);
    return;
  }
  let mut total = 0;
  let mut seen = Vec::new();
  for shot in &SHOTS {
    let result = make(&shell, &dir, shot, &mut seen).await;
    let line = match &result {
      Ok(bytes) => format!("{} written ({} KB)", file_name(shot.name), bytes.div_ceil(1024)),
      Err(problem) => format!("{} could not be made: {problem}", file_name(shot.name)),
    };
    total += result.as_ref().copied().unwrap_or(0);
    report
      .borrow_mut()
      .check(&format!("screenshots: {line}"), result.is_ok());
  }
  report.borrow_mut().check(
    &format!(
      "screenshots: all images together are {} KB, at most {} KB",
      total / 1024,
      MAX_TOTAL_BYTES / 1024
    ),
    total <= MAX_TOTAL_BYTES,
  );
}

/// Runs the generator on the main loop and quits when it is done; the exit code is 1 when a state could not be reached.
pub fn start(app: &adw::Application, shell: Shell, dir: PathBuf) {
  crate::smoke::block_real_input(&shell.window);
  let app = app.clone();
  let report: Report = Rc::new(std::cell::RefCell::new(SmokeReport::default()));
  let shell = Rc::new(shell);
  glib::spawn_future_local(async move {
    run(shell, dir, Rc::clone(&report)).await;
    print!("{}", report.borrow().render().replace("smoke: ", "screenshots: "));
    if !report.borrow().passed() {
      mark_failed();
    }
    app.quit();
  });
  glib::timeout_add_local_once(WATCHDOG, || std::process::exit(2));
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::collections::HashSet;

  #[test]
  fn the_names_are_unique_lowercase_and_file_safe() {
    let names: HashSet<&str> = SHOTS.iter().map(|shot| shot.name).collect();
    assert_eq!(names.len(), SHOTS.len());
    for shot in &SHOTS {
      assert!(
        shot
          .name
          .bytes()
          .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'),
        "{}",
        shot.name
      );
    }
  }

  #[test]
  fn every_scene_has_a_shot_and_the_names_make_the_references() {
    use Scene::*;
    for scene in [
      EmptyDocument,
      SketchConstraints,
      SizeBoxes,
      Extrude,
      Fillet,
      Timeline,
      Parameters,
      Export,
      Import,
      Measure,
      Browser,
      NewSketch,
      CreateMenu,
      Properties,
      Revolve,
      Sweep,
      Loft,
      Combine,
      Chamfer,
      Shell,
      Hole,
      Draft,
      Mirror,
      Pattern,
      Move,
      Scale,
      Plane,
      Axis,
      Settings,
      EditBar,
      Groups,
      ScaleAxes,
      HandlesMove,
      HandlesRotate,
      HandlesLocked,
      PickPlane,
      Shortcuts,
    ] {
      assert!(SHOTS.iter().any(|shot| shot.scene == scene), "{scene:?}");
    }
    assert_eq!(reference("browser"), "images/browser.png");
  }
}
