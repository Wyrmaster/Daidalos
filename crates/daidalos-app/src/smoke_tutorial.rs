//! The tutorial part of the smoke run (T-66, AC-11.7): the steps of the getting-started page performed through the
//! window as the page describes them (New Sketch on XY, a rectangle typed as 40 and 20, Fix, Finish Sketch, Extrude
//! 5 mm, Fillet of the four top edges with 2 mm, three timeline chips, STL export), and the written STL read back
//! with [`stl_facts`]: a closed, consistently oriented mesh of 40 x 20 x 5 mm. The file chooser is not shown: the
//! export goes through the same prepare and write steps the dialog uses.

use daidalos_model::document::{StepKind, StepState};
use gtk::gio::prelude::ActionGroupExt;

use crate::forms::dressup;
use crate::forms::extrude::{DISTANCE, PROFILE};
use crate::forms::field::RefValue;
use crate::smoke::{Report, sleep};
use crate::smoke_features::{commit, open, ready};
use crate::smoke_modify::top_edges;
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, click, wait_idle};
use crate::tools::event::{Modifiers, ToolEvent, ToolKey};
use crate::tools::tool::ToolState;
use crate::transfer::export_draft::{ExportDraft, ExportRequest};
use crate::window::Shell;

/// The numbers typed in the tutorial (the page quotes them in backticks).
pub const WIDTH_TEXT: &str = "40";
pub const HEIGHT_TEXT: &str = "20";
pub const EXTRUDE_TEXT: &str = "5 mm";
pub const FILLET_TEXT: &str = "2 mm";
/// What the tutorial's plate must measure (mm).
pub const PLATE_SIZE: [f64; 3] = [40.0, 20.0, 5.0];
/// The plate's volume before the fillet (mm3); the fillet only takes material away.
pub const PLATE_VOLUME: f64 = 4000.0;

/// What a binary STL file contains.
#[derive(Debug, PartialEq)]
pub struct StlFacts {
  pub triangles: usize,
  /// The size of the bounding box in mm.
  pub size: [f64; 3],
  /// Every edge is shared by exactly two triangles, once in each direction (a closed, oriented mesh).
  pub closed: bool,
  /// The enclosed volume in mm3 (positive when the normals point outward).
  pub volume: f64,
}

fn float(bytes: &[u8], at: usize) -> Option<f64> {
  let raw = bytes.get(at..at + 4)?;
  let value = f64::from(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]));
  value.is_finite().then_some(value)
}

fn corner(bytes: &[u8], at: usize) -> Option<[f64; 3]> {
  Some([float(bytes, at)?, float(bytes, at + 4)?, float(bytes, at + 8)?])
}

/// The key of a vertex: coordinates rounded to a thousandth of a millimetre.
fn key(point: [f64; 3]) -> [i64; 3] {
  point.map(|value| (value * 1000.0).round() as i64)
}

/// The three corners of triangle number `index`.
fn triangle(bytes: &[u8], index: usize) -> Option<[[f64; 3]; 3]> {
  let base = 84 + 50 * index + 12;
  Some([
    corner(bytes, base)?,
    corner(bytes, base + 12)?,
    corner(bytes, base + 24)?,
  ])
}

/// The volume of the tetrahedron between the origin and the triangle (signed).
fn tetrahedron([a, b, c]: [[f64; 3]; 3]) -> f64 {
  (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
}

type Edges = std::collections::HashMap<([i64; 3], [i64; 3]), i32>;

/// Each directed edge is used once and its reverse once.
fn is_closed(edges: &Edges) -> bool {
  edges
    .iter()
    .all(|(&(from, to), &used)| used == 1 && edges.get(&(to, from)) == Some(&1))
}

/// Reads a binary STL: 80 header bytes, the triangle count, then 50 bytes per triangle. `None` when the length does not
/// match the count or a number is not finite.
pub fn stl_facts(bytes: &[u8]) -> Option<StlFacts> {
  let count = u32::from_le_bytes(bytes.get(80..84)?.try_into().ok()?) as usize;
  if bytes.len() != 84 + 50 * count || count == 0 {
    return None;
  }
  let mut edges = Edges::new();
  let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
  let mut volume = 0.0;
  for index in 0..count {
    let points = triangle(bytes, index)?;
    for (at, point) in points.iter().enumerate() {
      for axis in 0..3 {
        low[axis] = low[axis].min(point[axis]);
        high[axis] = high[axis].max(point[axis]);
      }
      *edges.entry((key(*point), key(points[(at + 1) % 3]))).or_default() += 1;
    }
    volume += tetrahedron(points);
  }
  Some(StlFacts {
    triangles: count,
    size: [high[0] - low[0], high[1] - low[1], high[2] - low[2]],
    closed: is_closed(&edges),
    volume,
  })
}

/// Whether `facts` describe the tutorial's plate with rounded top edges: closed, 40 x 20 x 5 mm, a volume a little
/// under the plain plate, and more triangles than the 12 of a box.
pub fn is_the_plate(facts: &StlFacts) -> bool {
  let size_ok = facts
    .size
    .iter()
    .zip(PLATE_SIZE)
    .all(|(found, wanted)| (found - wanted).abs() < 1e-3);
  let rounded_away = PLATE_VOLUME - facts.volume;
  facts.closed && size_ok && facts.triangles > 12 && rounded_away > 1.0 && rounded_away < 0.22 * 4.0 * 120.0
}

fn key_event(shell: &Shell, key: ToolKey) {
  shell.tools.dispatch(&ToolEvent::Key {
    key,
    modifiers: Modifiers::default(),
  });
}

fn type_text(shell: &Shell, text: &str) {
  text.chars().for_each(|c| key_event(shell, ToolKey::Char(c)));
}

fn status(shell: &Shell) -> String {
  shell.tools.status().map(|status| status.text).unwrap_or_default()
}

fn chips(shell: &Shell) -> Vec<String> {
  shell.timeline.shown().into_iter().map(|item| item.name).collect()
}

/// "Sketch the profile" and "Constrain the sketch": New Sketch, XY, a rectangle typed as 40 Tab 20 Enter, Fix, Finish.
async fn sketch(shell: &Shell, report: &Report) -> bool {
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  wait_for(|| shell.tools.active_tool() == Some("sketch")).await;
  action(shell, "plane-xy");
  let started = wait_for(|| shell.tools.sketch_frame().is_some()).await;
  shell.viewport.settle_camera();
  sleep(50).await;
  action(shell, "rectangle");
  click(shell, (0.0, 0.0));
  type_text(shell, WIDTH_TEXT);
  key_event(shell, ToolKey::Tab);
  type_text(shell, HEIGHT_TEXT);
  key_event(shell, ToolKey::Enter);
  wait_idle(shell).await;
  let loose = wait_for(|| status(shell).starts_with("2 degrees of freedom")).await;
  report.borrow_mut().check(
    "tutorial: a rectangle typed as 40 Tab 20 Enter leaves 2 degrees of freedom",
    started && loose,
  );
  key_event(shell, ToolKey::Escape);
  click(shell, (0.0, 0.0));
  action(shell, "fix");
  let fixed = wait_for(|| status(shell).starts_with("Fully constrained")).await;
  report.borrow_mut().check(
    "tutorial: Fix on the lower left corner makes the sketch 'Fully constrained'",
    fixed,
  );
  action(shell, "finish");
  let ended = wait_for(|| shell.tools.last_end() == Some(("sketch", ToolState::Committed))).await;
  wait_idle(shell).await;
  started && fixed && ended
}

/// "Extrude the profile": the profile of the sketch, 5 mm, New body.
async fn extrude(shell: &Shell, report: &Report) -> bool {
  let sketch = shell
    .session
    .document()
    .timeline()
    .iter()
    .rev()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))
    .map(|step| step.id);
  let profile = sketch.zip(shell.session.model()).and_then(|(step, model)| {
    let output = model.sketch_output(step)?;
    Some(RefValue::Profile(daidalos_model::document::ProfileRef {
      sketch: step,
      profile: output.profiles.first()?.id.value(),
    }))
  });
  let (Some(profile), Some((panel, form))) = (profile, open(shell, "extrude").await) else {
    report
      .borrow_mut()
      .check("tutorial: the sketch has one profile and Extrude opens", false);
    return false;
  };
  form.set_refs(PROFILE, vec![profile]);
  form.set_text(DISTANCE, EXTRUDE_TEXT);
  ready(&form).await;
  let done = commit(shell, &panel, "extrude").await;
  let volume = crate::smoke_features::model_volumes(shell);
  report.borrow_mut().check(
    "tutorial: Extrude of 5 mm makes one body of 40 x 20 x 5 mm (4000 mm3)",
    done && volume.len() == 1 && (volume[0] - PLATE_VOLUME).abs() < 1e-3,
  );
  done
}

/// "Round the edges with a fillet": the four edges of the top face, 2 mm.
async fn fillet(shell: &Shell, report: &Report) -> bool {
  let Some((panel, form)) = open(shell, "fillet").await else {
    return false;
  };
  let edges = top_edges(shell);
  let four = edges.len() == 4;
  form.set_refs(dressup::EDGES, edges);
  form.set_text(dressup::SIZE, FILLET_TEXT);
  ready(&form).await;
  let done = commit(shell, &panel, "fillet").await;
  let volume = crate::smoke_features::model_volumes(shell);
  let step_ok = shell
    .session
    .document()
    .timeline()
    .last()
    .is_some_and(|step| matches!(step.state, StepState::Ok));
  report.borrow_mut().check(
    "tutorial: Fillet of the four top edges with 2 mm takes a little material away and the step is fine",
    four
      && done
      && step_ok
      && volume
        .first()
        .is_some_and(|v| *v < PLATE_VOLUME - 1.0 && *v > PLATE_VOLUME - 106.0),
  );
  report.borrow_mut().check(
    "tutorial: the timeline shows the chips Sketch, Extrude and Fillet",
    chips(shell)
      .iter()
      .map(|name| name.split(':').next().unwrap_or(""))
      .eq(["Sketch", "Extrude", "Fillet"]),
  );
  done
}

/// "Export an STL file": binary STL of all visible bodies at normal quality, read back and checked.
async fn export(shell: &Shell, report: &Report) {
  let path = std::env::temp_dir().join(format!("daidalos-smoke-tutorial-{}.stl", std::process::id()));
  let request = ExportRequest {
    draft: ExportDraft::new(false),
    selected: Vec::new(),
  };
  let written = match shell.transfer.prepare(&request).await {
    Ok(prepared) => crate::transfer::write(prepared, &path).await,
    Err(message) => Err(message),
  };
  let summary = written.as_ref().ok();
  report.borrow_mut().check(
    "tutorial: the export reports one closed body of 40 x 20 x 5 mm without warnings",
    summary.is_some_and(|summary| {
      summary.parts.len() == 1
        && summary.is_watertight()
        && summary.warnings().is_empty()
        && summary
          .size_mm()
          .iter()
          .zip(PLATE_SIZE)
          .all(|(a, b)| (a - b).abs() < 1e-3)
    }),
  );
  let facts = std::fs::read(&path).ok().and_then(|bytes| stl_facts(&bytes));
  report.borrow_mut().check(
    &format!("tutorial: the STL file is a closed, outward mesh of the rounded plate ({facts:?})"),
    facts.as_ref().is_some_and(is_the_plate),
  );
  if let Err(error) = std::fs::remove_file(&path) {
    eprintln!("daidalos: smoke file not removed: {error}");
  }
}

pub async fn run(shell: &Shell, report: &Report) {
  ActionGroupExt::activate_action(&shell.window, "new", None);
  let empty = wait_for(|| shell.session.document().timeline().is_empty() && !shell.session.is_dirty()).await;
  report
    .borrow_mut()
    .check("tutorial: the tutorial starts from an empty document", empty);
  if empty && sketch(shell, report).await && extrude(shell, report).await && fillet(shell, report).await {
    export(shell, report).await;
  }
}
