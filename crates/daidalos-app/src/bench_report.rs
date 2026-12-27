//! The numbers of a benchmark run and how they are printed: pure data and formatting, unit tested.

use std::fmt::Write;

use crate::viewport::probe::GpuInfo;

/// Average, 95th percentile, maximum and count of a list of milliseconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
  pub avg: f64,
  pub p95: f64,
  pub max: f64,
  pub count: usize,
}

impl Series {
  pub fn of(mut values: Vec<f64>) -> Self {
    values.retain(|value| value.is_finite());
    if values.is_empty() {
      return Self::default();
    }
    values.sort_by(f64::total_cmp);
    let rank = ((values.len() as f64 * 0.95).ceil() as usize).clamp(1, values.len());
    Self {
      avg: values.iter().sum::<f64>() / values.len() as f64,
      p95: values[rank - 1],
      max: values[values.len() - 1],
      count: values.len(),
    }
  }

  /// Frames per second at the average frame time.
  pub fn fps(&self) -> f64 {
    if self.avg > 0.0 { 1000.0 / self.avg } else { 0.0 }
  }
}

/// One display mode of the orbit run.
#[derive(Clone, Debug)]
pub struct PhaseResult {
  pub name: String,
  pub frames: usize,
  /// CPU + GPU time of one `render()` (glFinish at the end): what a frame costs, not limited by the display.
  pub cost: Series,
  /// The part of it the CPU spent until `render()` returned.
  pub submit: Series,
  /// Interval between frame clock ticks: the rate the compositor really delivered (limited by the display).
  pub clock: Series,
}

/// Tessellation and upload of one body.
#[derive(Clone, Debug)]
pub struct BodyTiming {
  pub name: String,
  pub triangles: usize,
  pub segments: usize,
  pub faces: usize,
  pub edges: usize,
  pub tessellation_ms: f64,
  pub upload_ms: f64,
}

/// Re-feeding one body to the scene.
#[derive(Clone, Debug)]
pub struct UpdateTiming {
  /// The scene update on the CPU (selection retargeting included).
  pub apply_ms: f64,
  /// The frame that uploaded the new buffers.
  pub first_frame_ms: f64,
  /// The same scene's average frame afterwards.
  pub idle_frame_ms: f64,
}

/// Resident memory in kB at three points.
#[derive(Clone, Debug)]
pub struct Rss {
  pub start_kb: u64,
  pub model_kb: u64,
  pub end_kb: u64,
}

#[derive(Clone, Debug)]
pub struct BenchReport {
  pub gpu: GpuInfo,
  /// Viewport size in logical pixels and the scale factor.
  pub viewport_size: ((i32, i32), i32),
  pub triangles: usize,
  /// From the start of the measurement until the whole model was in the scene and drawn.
  pub model_ms: f64,
  pub bodies: Vec<BodyTiming>,
  pub phases: Vec<PhaseResult>,
  pub pick_gpu: Series,
  pub pick_cpu: Series,
  pub update: UpdateTiming,
  pub rss: Rss,
}

fn mb(kb: u64) -> f64 {
  kb as f64 / 1024.0
}

impl BenchReport {
  pub fn table(&self) -> String {
    let mut out = String::new();
    let ((width, height), scale) = self.viewport_size;
    let _ = writeln!(
      out,
      "bench: {} triangles, GPU {}, viewport {width}x{height} (scale {scale}), MSAA {}x{}",
      self.triangles,
      self.gpu.name,
      self.gpu.samples,
      if self.gpu.direct {
        " (direct, no off-screen target)"
      } else {
        ""
      }
    );
    let loader = self.gpu.loader;
    let _ = writeln!(
      out,
      "bench: {} GL functions, {} were lazy libepoxy stubs, {} replaced by the real function",
      loader.functions, loader.stubs, loader.resolved
    );
    let _ = writeln!(out, "bench: model in the scene and drawn after {:.0} ms", self.model_ms);
    let _ = writeln!(
      out,
      "\nbody                      tris  segments faces edges  tessellate   upload"
    );
    for body in &self.bodies {
      let _ = writeln!(
        out,
        "{:<22} {:>7} {:>9} {:>5} {:>5} {:>8.1} ms {:>6.2} ms",
        body.name, body.triangles, body.segments, body.faces, body.edges, body.tessellation_ms, body.upload_ms
      );
    }
    let _ = writeln!(
      out,
      "\n{:<50} {:>6} | frame cost avg / p95 / max (ms)  fps  cpu | frame clock avg / p95 / max (ms)  fps",
      "orbit phase", "frames"
    );
    for phase in &self.phases {
      let _ = writeln!(
        out,
        "{:<50} {:>6} | {:>7.3} {:>7.3} {:>7.3} {:>7.1} {:>6.3} | {:>7.2} {:>7.2} {:>7.2} {:>7.1}",
        phase.name,
        phase.frames,
        phase.cost.avg,
        phase.cost.p95,
        phase.cost.max,
        phase.cost.fps(),
        phase.submit.avg,
        phase.clock.avg,
        phase.clock.p95,
        phase.clock.max,
        phase.clock.fps()
      );
    }
    self.write_rest(&mut out);
    out
  }

  fn write_rest(&self, out: &mut String) {
    let line = |name: &str, s: &Series| {
      format!(
        "{name}: avg {:.2} ms, p95 {:.2} ms, max {:.2} ms ({} picks)\n",
        s.avg, s.p95, s.max, s.count
      )
    };
    let _ = writeln!(out);
    out.push_str(&line("pick (id pass + readbacks)", &self.pick_gpu));
    out.push_str(&line("pick (CPU reference picker) ", &self.pick_cpu));
    let _ = writeln!(
      out,
      "model update (one body replaced): scene update {:.2} ms, first frame {:.2} ms (steady frame {:.2} ms)",
      self.update.apply_ms, self.update.first_frame_ms, self.update.idle_frame_ms
    );
    let _ = writeln!(
      out,
      "memory (RSS): at start {:.0} MB, model shown {:.0} MB (+{:.0}), after the run {:.0} MB (+{:.0})",
      mb(self.rss.start_kb),
      mb(self.rss.model_kb),
      mb(self.rss.model_kb.saturating_sub(self.rss.start_kb)),
      mb(self.rss.end_kb),
      mb(self.rss.end_kb.saturating_sub(self.rss.start_kb))
    );
  }

  pub fn json(&self) -> String {
    let series = |s: &Series| {
      format!(
        "{{\"avg_ms\":{:.4},\"p95_ms\":{:.4},\"max_ms\":{:.4},\"fps\":{:.2},\"count\":{}}}",
        s.avg,
        s.p95,
        s.max,
        s.fps(),
        s.count
      )
    };
    let phases: Vec<String> = self
      .phases
      .iter()
      .map(|p| {
        format!(
          "{{\"name\":{:?},\"frames\":{},\"cost\":{},\"submit\":{},\"clock\":{}}}",
          p.name,
          p.frames,
          series(&p.cost),
          series(&p.submit),
          series(&p.clock)
        )
      })
      .collect();
    let bodies: Vec<String> = self
      .bodies
      .iter()
      .map(|b| {
        format!(
          "{{\"name\":{:?},\"triangles\":{},\"segments\":{},\"faces\":{},\"edges\":{},\"tessellation_ms\":{:.3},\"upload_ms\":{:.3}}}",
          b.name, b.triangles, b.segments, b.faces, b.edges, b.tessellation_ms, b.upload_ms
        )
      })
      .collect();
    format!(
      "{{\"gpu\":{:?},\"samples\":{},\"triangles\":{},\"model_ms\":{:.1},\"bodies\":[{}],\"phases\":[{}],\
       \"pick_gpu\":{},\"pick_cpu\":{},\"update\":{{\"apply_ms\":{:.3},\"first_frame_ms\":{:.3},\"idle_frame_ms\":{:.3}}},\
       \"rss_kb\":{{\"start\":{},\"model\":{},\"end\":{}}}}}\n",
      self.gpu.name,
      self.gpu.samples,
      self.triangles,
      self.model_ms,
      bodies.join(","),
      phases.join(","),
      series(&self.pick_gpu),
      series(&self.pick_cpu),
      self.update.apply_ms,
      self.update.first_frame_ms,
      self.update.idle_frame_ms,
      self.rss.start_kb,
      self.rss.model_kb,
      self.rss.end_kb
    )
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_series_has_average_percentile_and_maximum() {
    let series = Series::of((1..=100).map(f64::from).collect());
    assert_eq!(series.count, 100);
    assert!((series.avg - 50.5).abs() < 1e-9);
    assert_eq!(series.p95, 95.0);
    assert_eq!(series.max, 100.0);
    assert!((series.fps() - 1000.0 / 50.5).abs() < 1e-9);
  }

  #[test]
  fn an_empty_or_non_finite_series_is_all_zero() {
    assert_eq!(Series::of(vec![f64::NAN]), Series::default());
    assert_eq!(Series::default().fps(), 0.0);
  }
}
