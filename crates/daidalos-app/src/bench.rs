//! Benchmark mode (`--bench`, T-33): loads the `heavy` demo (about 50 000 triangles), orbits the camera in several display
//! modes and measures what AC-2.7 is about. It reports numbers and checks only that something was drawn without GL
//! errors; whether the numbers are good enough is a judgement of the owner (`docs/performance.md`).

use std::path::PathBuf;

use std::rc::Rc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use adw::prelude::*;
use daidalos_model::document::BodyId;
use glam::Vec2;
use gtk::gio::prelude::ActionGroupExt;

use crate::bench_report::{BenchReport, BodyTiming, PhaseResult, Rss, Series, UpdateTiming};
use crate::smoke::sleep;
use crate::viewport::geometry::BodyKind;
use crate::viewport::job::{GeometryCache, body_geometry};
use crate::viewport::scene::ShadingMode;
use crate::viewport::selection::SelectionItem;
use crate::viewport::widget::{GlStatus, Viewport};
use crate::window::Shell;

/// What `--bench` was asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BenchOptions {
  /// Frames of every orbit phase.
  pub frames: usize,
  /// Where to write the numbers as JSON as well.
  pub json: Option<PathBuf>,
}

pub const DEFAULT_FRAMES: usize = 300;

impl Default for BenchOptions {
  fn default() -> Self {
    Self {
      frames: DEFAULT_FRAMES,
      json: None,
    }
  }
}
/// Pixels of drag per frame while orbiting (a brisk but steady hand).
const ORBIT_STEP: f32 = 6.0;
/// Pick positions per direction; the id pass runs on a grid of this many columns and rows.
const PICK_GRID: usize = 6;
const WATCHDOG: Duration = Duration::from_secs(240);

struct Phase {
  name: &'static str,
  shading: ShadingMode,
  /// Grid, planes, axes, cube, selection and hover.
  extras: bool,
}

const PHASES: [Phase; 3] = [
  Phase {
    name: "shaded+edges, grid/planes/axes, selection+hover",
    shading: ShadingMode::ShadedEdges,
    extras: true,
  },
  Phase {
    name: "wireframe, grid/planes/axes, selection+hover",
    shading: ShadingMode::Wireframe,
    extras: true,
  },
  Phase {
    name: "shaded+edges, model only",
    shading: ShadingMode::ShadedEdges,
    extras: false,
  },
];

/// Resident memory of this process in kB.
fn rss_kb() -> u64 {
  std::fs::read_to_string("/proc/self/status")
    .ok()
    .and_then(|text| {
      text
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
    })
    .unwrap_or(0)
}

async fn wait_until(limit_ms: u64, ready: impl Fn() -> bool) -> bool {
  for _ in 0..limit_ms / 20 {
    if ready() {
      return true;
    }
    sleep(20).await;
  }
  ready()
}

fn selection_for(viewport: &Viewport) -> (Vec<SelectionItem>, Option<SelectionItem>) {
  let ids = viewport.body_ids();
  let kind = |id: BodyId| viewport.geometry(id).map(|geometry| geometry.kind);
  let solid = ids.iter().copied().find(|id| kind(*id) == Some(BodyKind::Solid));
  let mesh = ids.iter().copied().find(|id| kind(*id) == Some(BodyKind::Mesh));
  let mut selected: Vec<SelectionItem> = solid
    .map(|body| SelectionItem::Face { body, index: 3 })
    .into_iter()
    .collect();
  selected.extend(mesh.map(SelectionItem::Body));
  (selected, solid.map(|body| SelectionItem::Edge { body, index: 5 }))
}

fn set_extras(viewport: &Viewport, on: bool) {
  crate::smoke_gl::set_extras(viewport, on);
  let (selected, hover) = selection_for(viewport);
  if on {
    viewport.selection().set(selected);
    viewport.selection().set_hover(hover);
  } else {
    viewport.selection().clear();
    viewport.selection().set_hover(None);
  }
}

/// Orbits for `frames` frames in one display mode and collects the frame cost and the frame clock intervals.
async fn run_phase(viewport: &Rc<Viewport>, phase: &Phase, frames: usize) -> PhaseResult {
  viewport.set_shading(phase.shading);
  set_extras(viewport, phase.extras);
  viewport.show_view_fitted(crate::viewport::pose::StandardView::Isometric, false);
  sleep(200).await;
  viewport.start_probe();
  let run = viewport.start_orbit(frames, ORBIT_STEP);
  wait_until(60_000, || run.borrow().done).await;
  sleep(50).await;
  let costs = viewport.take_probe();
  viewport.stop_probe();
  let submit = Series::of(costs.iter().map(|cost| cost.submit_ms).collect());
  let intervals = std::mem::take(&mut run.borrow_mut().intervals);
  PhaseResult {
    name: phase.name.to_string(),
    frames: costs.len(),
    cost: Series::of(costs.iter().map(|cost| cost.total_ms).collect()),
    submit,
    clock: Series::of(intervals),
  }
}

/// The tessellation of every body from scratch (no cache) and the time to upload it.
fn time_bodies(shell: &Shell) -> Vec<BodyTiming> {
  let viewport = &shell.viewport;
  let Some(model) = shell.session.model() else {
    return Vec::new();
  };
  let (cache, revisions) = (std::sync::Mutex::new(GeometryCache::default()), AtomicU64::new(1000));
  let mut timings = Vec::new();
  for id in viewport.body_ids() {
    let started = Instant::now();
    let geometry = body_geometry(&model, id, viewport.quality(), &cache, &revisions, 0);
    let tessellation_ms = started.elapsed().as_secs_f64() * 1000.0;
    let Ok(geometry) = geometry else {
      continue;
    };
    timings.push(BodyTiming {
      name: format!("{id} ({:?})", geometry.kind),
      triangles: geometry.triangle_count(),
      segments: geometry.segments.len(),
      faces: geometry.face_ranges.len(),
      edges: geometry.edge_ranges.len(),
      tessellation_ms,
      upload_ms: viewport.time_upload(id).unwrap_or(f64::NAN),
    });
  }
  timings
}

/// Id pass latency over a grid of positions (and the CPU picker for reference).
fn time_picks(viewport: &Viewport) -> (Series, Series) {
  let (width, height) = viewport.area_size();
  let (mut gpu, mut cpu) = (Vec::new(), Vec::new());
  for row in 0..PICK_GRID {
    for column in 0..PICK_GRID {
      let at = Vec2::new(
        width as f32 * (column as f32 + 0.5) / PICK_GRID as f32,
        height as f32 * (row as f32 + 0.5) / PICK_GRID as f32,
      );
      let started = Instant::now();
      let _ = viewport.candidates_gl(at);
      gpu.push(started.elapsed().as_secs_f64() * 1000.0);
      let started = Instant::now();
      let _ = viewport.candidates_cpu(at);
      cpu.push(started.elapsed().as_secs_f64() * 1000.0);
    }
  }
  (Series::of(gpu), Series::of(cpu))
}

/// Replaces the geometry of the biggest body as a rebuild would and measures the scene update and the next frame.
async fn time_update(viewport: &Rc<Viewport>) -> UpdateTiming {
  let biggest = viewport
    .body_ids()
    .into_iter()
    .max_by_key(|id| viewport.geometry(*id).map_or(0, |geometry| geometry.triangle_count()));
  viewport.start_probe();
  sleep(100).await;
  viewport.take_probe();
  let apply_ms = biggest.and_then(|id| viewport.replace_body(id)).unwrap_or(f64::NAN);
  wait_until(2_000, || viewport.probe_len() > 0).await;
  let first = viewport.take_probe().first().map_or(f64::NAN, |cost| cost.total_ms);
  viewport.stop_probe();
  UpdateTiming {
    apply_ms,
    first_frame_ms: first,
    idle_frame_ms: f64::NAN,
  }
}

fn sanity(report: &BenchReport, viewport: &Viewport) -> Vec<String> {
  let mut problems = Vec::new();
  if report.phases.iter().any(|phase| phase.frames == 0) {
    problems.push("a phase rendered no frames".to_string());
  }
  let (_, errors) = viewport.gpu_report();
  if errors != 0 {
    problems.push(format!("{errors} GL errors"));
  }
  if report.bodies.len() < 2 {
    problems.push("the heavy demo did not produce two bodies".to_string());
  }
  problems
}

/// Why a run produced no report.
enum Stop {
  /// No GL here: not a failure of the program.
  Skipped(String),
  Failed(String),
}

/// Waits for the GL context and for the whole demo model; returns the milliseconds the model took.
async fn wait_ready(viewport: &Viewport) -> Result<f64, Stop> {
  if !wait_until(6_000, || viewport.status() != GlStatus::Pending).await {
    return Err(Stop::Skipped("the GL area was not realized within 6 s".to_string()));
  }
  if let GlStatus::Failed(reason) = viewport.status() {
    return Err(Stop::Skipped(format!("no GL context: {reason}")));
  }
  let started = Instant::now();
  if !wait_until(120_000, || viewport.is_complete() && viewport.frames() > 2).await {
    return Err(Stop::Failed("the heavy demo did not arrive within 120 s".to_string()));
  }
  Ok(started.elapsed().as_secs_f64() * 1000.0)
}

async fn measure(shell: &Rc<Shell>, options: &BenchOptions) -> Result<BenchReport, Stop> {
  let viewport = &shell.viewport;
  let rss_start = rss_kb();
  let model_ms = wait_ready(viewport).await?;
  sleep(500).await;
  let rss_model = rss_kb();
  let gpu = viewport
    .gpu_info()
    .ok_or_else(|| Stop::Failed("no renderer".to_string()))?;
  let bodies = time_bodies(shell);
  let mut phases = Vec::new();
  for phase in &PHASES {
    phases.push(run_phase(viewport, phase, options.frames).await);
  }
  set_extras(viewport, true);
  let (pick_gpu, pick_cpu) = time_picks(viewport);
  let mut update = time_update(viewport).await;
  update.idle_frame_ms = phases.first().map_or(f64::NAN, |phase| phase.cost.avg);
  Ok(BenchReport {
    gpu,
    viewport_size: (viewport.area_size(), shell.window.scale_factor()),
    triangles: viewport.triangle_count(),
    model_ms,
    bodies,
    phases,
    pick_gpu,
    pick_cpu,
    update,
    rss: Rss {
      start_kb: rss_start,
      model_kb: rss_model,
      end_kb: rss_kb(),
    },
  })
}

/// The side panels are hidden so the viewport has the whole window (the larger the area, the more pixels to fill).
fn hide_panels(shell: &Shell) {
  for action in ["toggle-browser", "toggle-properties"] {
    ActionGroupExt::activate_action(&shell.window, action, None);
  }
}

/// Runs the benchmark, prints the table (and writes the JSON file), and quits the application.
pub fn start(app: &adw::Application, shell: Shell, options: BenchOptions) {
  use gtk::glib;
  let shell = Rc::new(shell);
  let app = app.clone();
  glib::spawn_future_local(async move {
    hide_panels(&shell);
    sleep(300).await;
    shell.window.set_default_size(1400, 900);
    let verdict = match measure(&shell, &options).await {
      Ok(report) => finish(&report, &shell.viewport, &options),
      Err(Stop::Skipped(note)) => {
        println!("bench: SKIPPED ({note})");
        true
      }
      Err(Stop::Failed(note)) => {
        println!("FAIL bench: {note}\nbench: FAILED");
        false
      }
    };
    if !verdict {
      crate::smoke::mark_failed();
    }
    app.quit();
  });
  glib::timeout_add_local_once(WATCHDOG, || std::process::exit(2));
}

fn finish(report: &BenchReport, viewport: &Viewport, options: &BenchOptions) -> bool {
  print!("{}", report.table());
  if let Some(path) = &options.json
    && let Err(error) = std::fs::write(path, report.json())
  {
    println!("bench: the JSON file {} could not be written: {error}", path.display());
    return false;
  }
  let loader = report.gpu.loader;
  if loader.resolved != loader.stubs {
    println!(
      "warning: {} of {} libepoxy stubs could not be replaced by the real GL function",
      loader.stubs - loader.resolved,
      loader.stubs
    );
  }
  let problems = sanity(report, viewport);
  for problem in &problems {
    println!("FAIL bench: {problem}");
  }
  println!(
    "{}",
    if problems.is_empty() {
      "bench: DONE"
    } else {
      "bench: FAILED"
    }
  );
  problems.is_empty()
}
