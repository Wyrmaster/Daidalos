//! The viewport part of the smoke run: loads the demo bracket, draws it in several modes, reads the frames back and checks
//! them, and writes screenshots. Skips (and says so) when there is no GL context.

use crate::keymap::table::Scope;
use adw::prelude::*;
use daidalos_kernel::MeshQuality;
use glam::{Vec2, Vec3};
use gtk::{gdk, glib};
use std::path::Path;

use crate::smoke::{Report, screenshot_dir, sleep};
use crate::smoke_pick;
use crate::style::Rgba;
use crate::viewport::bounds::Aabb;
use crate::viewport::cube::cube_rect;
use crate::viewport::pose::StandardView;
use crate::viewport::scene::ShadingMode;
use crate::viewport::selection::SelectionItem;
use crate::viewport::widget::{Capture, GlStatus, Viewport};
use crate::window::Shell;

/// One way of looking at the demo: colour scheme, shading, projection and an optional standard view.
struct Scenario {
  name: &'static str,
  dark: bool,
  shading: ShadingMode,
  ortho: bool,
  view: Option<StandardView>,
}

const SCENARIOS: [Scenario; 9] = [
  Scenario {
    name: "viewport-shaded-edges-dark",
    dark: true,
    shading: ShadingMode::ShadedEdges,
    ortho: false,
    view: None,
  },
  Scenario {
    name: "viewport-wireframe-dark",
    dark: true,
    shading: ShadingMode::Wireframe,
    ortho: false,
    view: None,
  },
  Scenario {
    name: "viewport-shaded-edges-light",
    dark: false,
    shading: ShadingMode::ShadedEdges,
    ortho: false,
    view: None,
  },
  Scenario {
    name: "viewport-wireframe-light",
    dark: false,
    shading: ShadingMode::Wireframe,
    ortho: false,
    view: None,
  },
  Scenario {
    name: "viewport-hidden-line-light",
    dark: false,
    shading: ShadingMode::HiddenLine,
    ortho: false,
    view: None,
  },
  Scenario {
    name: "viewport-shaded-light",
    dark: false,
    shading: ShadingMode::Shaded,
    ortho: false,
    view: None,
  },
  Scenario {
    name: "viewport-ortho-iso-light",
    dark: false,
    shading: ShadingMode::ShadedEdges,
    ortho: true,
    view: None,
  },
  Scenario {
    name: "viewport-front-light",
    dark: false,
    shading: ShadingMode::ShadedEdges,
    ortho: false,
    view: Some(StandardView::Front),
  },
  Scenario {
    name: "viewport-top-dark",
    dark: true,
    shading: ShadingMode::ShadedEdges,
    ortho: false,
    view: Some(StandardView::Top),
  },
];

/// What is in a captured frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageStats {
  pub total: usize,
  /// Pixels that differ clearly from the background (model, edges, axes).
  pub strong: usize,
  /// Strong pixels close to the edge colour.
  pub edge_like: usize,
  /// Strong pixels that are not close to the edge colour: faces, axes.
  pub face_like: usize,
  /// Different colours among the strong pixels (a lit surface has many).
  pub distinct: usize,
}

const STRONG_DIFFERENCE: i32 = 40;
const EDGE_DISTANCE: i32 = 60;

fn channel(value: f32) -> i32 {
  (value.clamp(0.0, 1.0) * 255.0).round() as i32
}

fn distance(pixel: &[u8], color: Rgba) -> i32 {
  (0..3)
    .map(|i| (i32::from(pixel[i]) - channel(color[i])).abs())
    .max()
    .unwrap_or(0)
}

/// Counts what the frame shows, judged against the background and edge colours of the palette.
pub fn analyse(capture: &Capture, background: Rgba, edge: Rgba) -> ImageStats {
  let mut stats = ImageStats {
    total: capture.rgba.len() / 4,
    strong: 0,
    edge_like: 0,
    face_like: 0,
    distinct: 0,
  };
  let mut seen = std::collections::HashSet::new();
  for pixel in capture.rgba.as_chunks::<4>().0 {
    if distance(&pixel[..], background) < STRONG_DIFFERENCE {
      continue;
    }
    stats.strong += 1;
    if distance(&pixel[..], edge) < EDGE_DISTANCE {
      stats.edge_like += 1;
    } else {
      stats.face_like += 1;
    }
    seen.insert([pixel[0] >> 2, pixel[1] >> 2, pixel[2] >> 2]);
  }
  stats.distinct = seen.len();
  stats
}

fn write_png(capture: &Capture, path: &Path) -> Result<(), String> {
  let bytes = glib::Bytes::from(&capture.rgba);
  let texture = gdk::MemoryTexture::new(
    capture.width,
    capture.height,
    gdk::MemoryFormat::R8g8b8a8,
    &bytes,
    capture.width as usize * 4,
  );
  texture.save_to_png(path).map_err(|error| error.to_string())
}

pub(crate) fn force_scheme(dark: bool) {
  adw::StyleManager::default().set_color_scheme(if dark {
    adw::ColorScheme::ForceDark
  } else {
    adw::ColorScheme::ForceLight
  });
}

/// What a GL status means for the viewport checks: `None` while undecided, `Some(Ok)` to run, `Some(Err)` to skip.
fn gl_verdict(status: &GlStatus) -> Option<Result<(), String>> {
  match status {
    GlStatus::Ready => Some(Ok(())),
    GlStatus::Failed(reason) => Some(Err(format!("viewport: SKIPPED (no GL context: {reason})"))),
    GlStatus::Pending => None,
  }
}

/// Waits until the area has tried to make its GL context; false when there is none.
async fn wait_for_gl(viewport: &Viewport, report: &Report) -> bool {
  for _ in 0..60 {
    match gl_verdict(&viewport.status()) {
      Some(Ok(())) => return true,
      Some(Err(note)) => {
        report.borrow_mut().note(&note);
        return false;
      }
      None => sleep(100).await,
    }
  }
  report
    .borrow_mut()
    .note("viewport: SKIPPED (the GL area was not realized within 6 s)");
  false
}

async fn wait_for_model(viewport: &Viewport) -> bool {
  for _ in 0..300 {
    if viewport.is_complete() {
      return true;
    }
    sleep(50).await;
  }
  false
}

fn check_scene(viewport: &Viewport, report: &Report) {
  let mut report = report.borrow_mut();
  report.check(
    "viewport: demo bracket tessellated into two bodies",
    viewport.body_count() == 2,
  );
  report.check("viewport: the bodies have triangles", viewport.triangle_count() > 100);
  let (buffers, errors) = viewport.gpu_report();
  report.check("viewport: one GPU buffer set per body", buffers == 2);
  report.check("viewport: no GL errors so far", errors == 0);
  report.check(
    "viewport: no body failed to tessellate",
    viewport.failed_bodies().is_empty(),
  );
  report.check("viewport: frames were drawn", viewport.frames() > 0);
  check_fit(viewport, &mut report);
}

/// Every accelerator of the view actions was accepted by GTK (an unparsable one is dropped with a warning).
fn check_accelerators(shell: &Shell, report: &Report) {
  let Some(app) = shell.window.application() else {
    return;
  };
  let registered = crate::keymap::live::with(|keymap| {
    keymap
      .entries()
      .iter()
      .filter(|entry| entry.scope == Scope::Global && entry.id.starts_with("win.view-"))
      .all(|entry| app.accels_for_action(&entry.id).len() == keymap.keys(&entry.id).len())
  });
  report
    .borrow_mut()
    .check("viewport: every view accelerator is registered", registered);
}

/// After "fit" the middle of the model's box is in the middle of the viewport.
fn check_fit(viewport: &Viewport, report: &mut std::cell::RefMut<'_, crate::smoke::SmokeReport>) {
  viewport.fit_all(false);
  let camera = viewport.camera();
  let (width, height) = viewport.area_size();
  let middle = camera.project(camera.target(), None);
  let centred = middle.is_some_and(|at| (at - Vec2::new(width as f32, height as f32) * 0.5).length() < 1.5);
  report.check(
    "viewport: zoom to fit centres the model",
    centred && (50.0..1000.0).contains(&camera.distance()),
  );
}

/// "Zoom to selection" frames the bounds of the selection (the block of the demo: 50..64, -7..7, 0..20).
async fn check_selection_and_quality(viewport: &Viewport, report: &Report) {
  let block = Aabb {
    min: Vec3::new(50.0, -7.0, 0.0),
    max: Vec3::new(64.0, 7.0, 20.0),
  };
  let body = viewport
    .body_ids()
    .into_iter()
    .find(|id| viewport.geometry(*id).is_some_and(|g| g.bounds.min.x > 49.0));
  viewport.selection().set(body.map(SelectionItem::Body));
  viewport.fit_selection(false);
  let target = viewport.camera().target();
  report.borrow_mut().check(
    "viewport: zoom to selection targets the selection",
    (target - block.center()).length() < 1e-3,
  );
  viewport.selection().clear();
  let before = viewport.triangle_count();
  viewport.set_quality(MeshQuality::Coarse);
  sleep(100).await;
  wait_for_model(viewport).await;
  let coarse = viewport.triangle_count();
  viewport.set_quality(MeshQuality::Normal);
  sleep(100).await;
  wait_for_model(viewport).await;
  let mut report = report.borrow_mut();
  report.check("viewport: a coarser quality gives fewer triangles", coarse < before);
  report.check(
    "viewport: the original quality comes back",
    viewport.triangle_count() == before,
  );
}

/// Shows or hides everything that is not a body (grid, origin plane quads, cube; the axes always stay), so a frame can be judged by the model alone.
pub(crate) fn set_extras(viewport: &Viewport, shown: bool) {
  viewport.set_show_cube(shown);
  viewport.set_option(|options| {
    options.grid = shown;
    options.planes = shown;
  });
}

async fn capture_scenario(shell: &Shell, scenario: &Scenario) -> Option<(Capture, Capture)> {
  let viewport = &shell.viewport;
  force_scheme(scenario.dark);
  sleep(20).await;
  viewport.set_shading(scenario.shading);
  viewport.set_projection(if scenario.ortho {
    crate::viewport::camera::Projection::Orthographic
  } else {
    crate::viewport::camera::Projection::Perspective
  });
  viewport.show_view_fitted(scenario.view.unwrap_or(StandardView::Isometric), false);
  set_extras(viewport, false);
  sleep(10).await;
  let bare = viewport.capture(3000).await;
  set_extras(viewport, true);
  sleep(10).await;
  Some((bare?, viewport.capture(3000).await?))
}

fn check_capture(
  report: &Report,
  scenario: &Scenario,
  capture: &Capture,
  colors: &crate::viewport::colors::ViewportColors,
) {
  let stats = analyse(capture, colors.background, colors.edge);
  let share = |count: usize| count as f64 / stats.total.max(1) as f64;
  let name = scenario.name;
  let mut report = report.borrow_mut();
  report.check(
    &format!("{name}: the model is drawn (not only background)"),
    share(stats.strong) > 0.002,
  );
  let faces = scenario.shading.draws_faces() && scenario.shading.lits_faces();
  if faces {
    report.check(
      &format!("{name}: shaded pixels exist and vary"),
      share(stats.face_like) > 0.03 && stats.distinct > 16,
    );
  } else {
    report.check(
      &format!("{name}: no shaded faces (only lines)"),
      share(stats.strong) < 0.05,
    );
  }
  if scenario.shading.draws_edges() {
    report.check(&format!("{name}: edge pixels exist"), stats.edge_like > 50);
  }
  report.check(
    &format!("{name}: no GL errors {:?}", capture.gl_errors),
    capture.gl_errors.is_empty(),
  );
}

pub(crate) fn save_screenshot(report: &Report, name: &str, capture: &Capture) {
  let Some(dir) = screenshot_dir() else {
    return;
  };
  let result = std::fs::create_dir_all(&dir)
    .map_err(|error| error.to_string())
    .and_then(|()| write_png(capture, &dir.join(format!("{name}.png"))));
  if let Err(error) = &result {
    eprintln!("warning: screenshot {name} failed: {error}");
  }
  report
    .borrow_mut()
    .check(&format!("screenshot {name} written"), result.is_ok());
}

/// Standard view transitions: animated, ends exactly looking from the requested side.
async fn check_transitions(viewport: &Viewport, report: &Report) {
  viewport.show_view(StandardView::Right, false);
  viewport.show_view(StandardView::Top, true);
  let started = viewport.camera().is_animating();
  viewport.settle_camera();
  let camera = viewport.camera();
  let direction = (camera.eye() - camera.target()).normalize();
  {
    let mut report = report.borrow_mut();
    report.check("viewport: a standard view change is animated", started);
    report.check(
      "viewport: the animation ends in the top view",
      !camera.is_animating() && direction.z > 0.9999,
    );
  }
  check_frame_clock_transition(viewport, report).await;
}

/// One transition on the real frame clock (`ensure_tick`, `on_tick`): it must end exactly in the view. When the compositor
/// sends no frame callbacks (a covered window) it is skipped with a note after 5 s and never fails the run.
async fn check_frame_clock_transition(viewport: &Viewport, report: &Report) {
  viewport.show_view(StandardView::Right, false);
  viewport.show_view(StandardView::Left, true);
  let mut finished = false;
  for _ in 0..100 {
    sleep(50).await;
    if !viewport.camera().is_animating() {
      finished = true;
      break;
    }
  }
  if !finished {
    viewport.settle_camera();
    report
      .borrow_mut()
      .note("viewport: the frame clock transition was SKIPPED (no frame callbacks within 5 s)");
    return;
  }
  let camera = viewport.camera();
  let direction = (camera.eye() - camera.target()).normalize();
  report.borrow_mut().check(
    "viewport: a transition on the real frame clock ends exactly in the left view",
    (direction - StandardView::Left.eye_direction()).length() < 1e-3,
  );
}

/// A click on the middle of the view cube turns the camera to the side that faces it.
async fn check_cube_click(viewport: &Viewport, report: &Report) {
  viewport.show_view(StandardView::Front, false);
  sleep(10).await;
  let size = Vec2::new(viewport.area_size().0 as f32, viewport.area_size().1 as f32);
  let (origin, side) = cube_rect(size);
  let hit = viewport.click_cube(origin + Vec2::splat(side * 0.5));
  viewport.settle_camera();
  let camera = viewport.camera();
  let direction = (camera.eye() - camera.target()).normalize();
  report.borrow_mut().check(
    "viewport: a click on the view cube picks a view",
    hit && (direction - StandardView::Front.eye_direction()).length() < 1e-3,
  );
}

/// Draws and checks every scenario.
async fn run_scenarios(shell: &Shell, report: &Report) {
  for scenario in &SCENARIOS {
    let Some((bare, full)) = capture_scenario(shell, scenario).await else {
      report
        .borrow_mut()
        .check(&format!("{}: a frame was captured", scenario.name), false);
      continue;
    };
    check_capture(report, scenario, &bare, &shell.viewport.colors());
    save_screenshot(report, scenario.name, &full);
  }
}

/// Loads the demo and waits for it; false when the rest cannot run (no GL, or the model never arrived).
async fn prepare(shell: &Shell, report: &Report) -> bool {
  let viewport = &shell.viewport;
  crate::session::drive::load_demo(&shell.session, "bracket");
  if !wait_for_gl(viewport, report).await {
    return false;
  }
  let loaded = wait_for_model(viewport).await;
  report
    .borrow_mut()
    .check("viewport: the demo model arrives within 15 s", loaded);
  loaded
}

/// Runs every viewport check; returns after the last frame.
pub async fn run(shell: &Shell, report: &Report) {
  let viewport = &shell.viewport;
  if !prepare(shell, report).await {
    return;
  }
  sleep(200).await;
  check_scene(viewport, report);
  check_accelerators(shell, report);
  run_scenarios(shell, report).await;
  check_selection_and_quality(viewport, report).await;
  check_transitions(viewport, report).await;
  check_cube_click(viewport, report).await;
  smoke_pick::run(shell, report).await;
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

#[cfg(test)]
mod tests {
  use super::*;

  fn image(pixels: &[[u8; 3]]) -> Capture {
    Capture {
      width: pixels.len() as i32,
      height: 1,
      rgba: pixels.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
      gl_errors: Vec::new(),
    }
  }

  #[test]
  fn a_failed_context_skips_the_viewport_checks_with_the_reason_and_a_pending_one_waits() {
    assert_eq!(gl_verdict(&GlStatus::Ready), Some(Ok(())));
    assert_eq!(gl_verdict(&GlStatus::Pending), None);
    let note = gl_verdict(&GlStatus::Failed("no context".into())).unwrap().unwrap_err();
    assert!(note.starts_with("viewport: SKIPPED") && note.contains("no context"));
    let mut report = crate::smoke::SmokeReport::default();
    report.check("a", true);
    report.note(&note);
    assert!(report.passed() && report.render().contains("SKIPPED"));
  }

  #[test]
  fn an_empty_frame_has_no_strong_pixels() {
    let capture = image(&[[36, 36, 36]; 100]);
    let stats = analyse(&capture, [0.14, 0.14, 0.14, 1.0], [0.92; 4]);
    assert_eq!((stats.total, stats.strong, stats.distinct), (100, 0, 0));
  }

  #[test]
  fn edges_and_faces_are_told_apart_by_the_edge_colour() {
    let mut pixels = vec![[36, 36, 36]; 10];
    pixels.extend([[235, 235, 235]; 3]);
    pixels.extend([[130, 150, 180], [140, 160, 190]]);
    let stats = analyse(&image(&pixels), [0.14, 0.14, 0.14, 1.0], [0.92, 0.92, 0.92, 1.0]);
    assert_eq!((stats.strong, stats.edge_like, stats.face_like), (5, 3, 2));
    assert!(stats.distinct >= 2);
  }

  #[test]
  fn scenarios_cover_both_schemes_all_modes_and_both_projections() {
    assert!(SCENARIOS.iter().any(|s| s.dark) && SCENARIOS.iter().any(|s| !s.dark));
    for mode in ShadingMode::ALL {
      assert!(SCENARIOS.iter().any(|s| s.shading == mode), "{mode:?}");
    }
    assert!(SCENARIOS.iter().any(|s| s.ortho) && SCENARIOS.iter().any(|s| s.view.is_some()));
    let names: std::collections::HashSet<_> = SCENARIOS.iter().map(|s| s.name).collect();
    assert_eq!(names.len(), SCENARIOS.len());
  }
}
