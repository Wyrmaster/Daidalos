//! Hooks for the benchmark (`--bench`, T-33): frame cost measuring inside the render callback, a camera that orbits by
//! itself and timed GPU uploads. Nothing here runs in normal use; the cost probe is off until `start_probe`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use adw::prelude::*;
use daidalos_kernel::MeshQuality;
use daidalos_model::document::BodyId;
use gtk::glib;

use super::gl::loader::LoadStats;
use super::gl::renderer::Renderer;
use super::scene::SceneUpdate;
use super::widget::Viewport;

/// What an orbit run collected: the interval between frame clock ticks in milliseconds (the rate the compositor really
/// gave) and whether the run is over.
#[derive(Debug, Default)]
pub struct OrbitRun {
  pub intervals: Vec<f64>,
  pub done: bool,
  last: Option<i64>,
  ticks: usize,
}

/// What one frame cost in milliseconds.
#[derive(Clone, Copy, Debug)]
pub struct FrameCost {
  /// Until `render()` returned: the CPU work of recording the frame (the GPU runs behind it).
  pub submit_ms: f64,
  /// Until the GPU had finished everything (`glFinish`).
  pub total_ms: f64,
}

/// Facts about the GL side for the benchmark report.
#[derive(Clone, Debug)]
pub struct GpuInfo {
  pub name: String,
  pub samples: i32,
  pub direct: bool,
  /// How the GL functions were loaded.
  pub loader: LoadStats,
}

impl Viewport {
  /// Called by the render callback: when the probe is on, waits for the GPU and stores the time since `started`.
  pub(super) fn record_cost(&self, renderer: &Renderer, started: Option<Instant>) {
    let Some(started) = started else {
      return;
    };
    let submitted = started.elapsed().as_secs_f64() * 1000.0;
    renderer.finish();
    if let Some(costs) = self.probe.borrow_mut().as_mut() {
      costs.push(FrameCost {
        submit_ms: submitted,
        total_ms: started.elapsed().as_secs_f64() * 1000.0,
      });
    }
  }

  /// Switches the frame cost probe on (and empties it).
  pub fn start_probe(&self) {
    *self.probe.borrow_mut() = Some(Vec::new());
  }

  /// The frame costs since `start_probe`; empties the list.
  pub fn take_probe(&self) -> Vec<FrameCost> {
    self.probe.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default()
  }

  pub fn stop_probe(&self) {
    *self.probe.borrow_mut() = None;
  }

  pub fn probe_len(&self) -> usize {
    self.probe.borrow().as_ref().map_or(0, Vec::len)
  }

  pub fn quality(&self) -> MeshQuality {
    self.state.borrow().quality
  }

  pub fn gpu_info(&self) -> Option<GpuInfo> {
    let state = self.state.borrow();
    let renderer = state.renderer.as_ref()?;
    Some(GpuInfo {
      name: renderer.gpu_name(),
      samples: renderer.stats.samples,
      direct: renderer.stats.direct,
      loader: renderer.load_stats(),
    })
  }

  /// Uploads one body into throw-away buffers and returns the time in milliseconds (GPU finished).
  pub fn time_upload(&self, id: BodyId) -> Option<f64> {
    self.area.make_current();
    let state = self.state.borrow();
    let geometry = state.scene.geometry(id)?;
    state.renderer.as_ref()?.time_upload(geometry).ok()
  }

  /// Feeds the scene the geometry of a body again under a new revision, as a finished rebuild would, and returns the
  /// milliseconds the scene update took on the CPU (selection retargeting included). The next frame uploads it.
  pub fn replace_body(&self, id: BodyId) -> Option<f64> {
    let (generation, mut geometry) = {
      let state = self.state.borrow();
      (state.scene.generation(), state.scene.geometry(id)?.as_ref().clone())
    };
    geometry.revision += 1_000_000;
    let started = Instant::now();
    self.apply_update(SceneUpdate::Body {
      generation,
      id,
      geometry: Arc::new(geometry),
    });
    Some(started.elapsed().as_secs_f64() * 1000.0)
  }

  /// Turns the camera by `step` pixels of drag per frame clock tick for `frames` ticks and queues a redraw every tick,
  /// like a hand that keeps orbiting. Poll `OrbitRun::done`.
  pub fn start_orbit(self: &Rc<Self>, frames: usize, step: f32) -> Rc<RefCell<OrbitRun>> {
    let run = Rc::new(RefCell::new(OrbitRun::default()));
    let (weak, shared) = (Rc::downgrade(self), Rc::clone(&run));
    self.area.add_tick_callback(move |_, clock| {
      let Some(viewport) = weak.upgrade() else {
        return glib::ControlFlow::Break;
      };
      let mut run = shared.borrow_mut();
      let time = clock.frame_time();
      if let Some(last) = run.last {
        run.intervals.push((time - last) as f64 / 1000.0);
      }
      run.last = Some(time);
      run.ticks += 1;
      if run.ticks > frames {
        run.done = true;
        return glib::ControlFlow::Break;
      }
      let wobble = (run.ticks as f32 * 0.05).sin();
      viewport.state.borrow_mut().camera.orbit(step, wobble * 2.0);
      viewport.queue_render();
      glib::ControlFlow::Continue
    });
    run
  }
}
