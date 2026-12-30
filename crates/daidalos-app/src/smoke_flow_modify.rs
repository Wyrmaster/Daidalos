//! More tool dialogs of the flow part (T-82, AC-16.3, AC-16.6, AC-17.1, AC-17.2, AC-17.5): Chamfer and Shell picked with
//! real pointer clicks, and Extrude of a sketch on a planar face of the plate, picked by a click on the sketch. Every check
//! says what the field held afterwards.

use daidalos_kernel::Kernel;
use daidalos_model::document::{StepId, StepKind};
use glam::Vec3;

use crate::forms::dressup;
use crate::forms::extrude::{DISTANCE, PROFILE};
use crate::forms::field::RefValue;
use crate::forms::shell;
use crate::smoke::{Report, sleep};
use crate::smoke_features::{Dialog, commit, ready};
use crate::smoke_flow::{CTRL, ESCAPE, selected, world_pixel};
use crate::smoke_flow_sketches::{Place, Shape, make};
use crate::smoke_flow_tools::{KEY_X, PLATE, field, open_with_keys, toggle_on};
use crate::smoke_input::{RealInput, centre};
use crate::smoke_panels::wait_for;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;

/// X keysyms of the letters of the accelerators (Ctrl+Shift+H is Chamfer, Ctrl+Shift+T is Shell).
const KEY_H: u32 = 0x68;
const KEY_T: u32 = 0x74;

fn count_check(
  shell: &Shell,
  report: &Report,
  dialog: &Dialog,
  (tool, id): (&str, &str),
  (what, wanted): (&str, usize),
) {
  let (held, items) = (field(dialog, id), selected(shell));
  report.borrow_mut().check(
    &format!(
      "flow: {tool}, {what} (field: {} items, wanted at least {wanted}; selection: {items:?}; select toggle: {:?}; \
      viewport mode {:?})",
      held.len(),
      toggle_on(dialog, id),
      shell.viewport.mode()
    ),
    held.len() >= wanted,
  );
}

/// Chamfer: an edge clicked before the dialog opens is taken over; then real clicks with Select off.
async fn chamfer(shell: &Shell, input: &RealInput, report: &Report) {
  shell.viewport.selection().clear();
  shell.viewport.settle_camera();
  let edges = (
    world_pixel(shell, Vec3::new(PLATE.0, PLATE.1 / 2.0, PLATE.2)),
    world_pixel(shell, Vec3::new(PLATE.0 / 2.0, PLATE.1, PLATE.2)),
  );
  let (Some(right), Some(front)) = edges else {
    report
      .borrow_mut()
      .check("flow: the plate is on the screen for Chamfer", false);
    return;
  };
  // The pointer first rests on the edge, so the viewport has seen it before the press.
  input.move_to(front).await;
  sleep(200).await;
  input.click(front).await;
  let before = selected(shell);
  report.borrow_mut().check(
    &format!("flow: a real click on a top edge of the plate selects an edge for Chamfer (selection: {before:?})"),
    before.iter().any(|item| matches!(item, SelectionItem::Edge { .. })),
  );
  let Some(dialog) = open_with_keys(shell, input, "chamfer", KEY_H).await else {
    report
      .borrow_mut()
      .check("flow: Ctrl+Shift+H opens the Chamfer dialog (real keys)", false);
    return;
  };
  sleep(300).await;
  let which = ("Chamfer", dressup::EDGES);
  count_check(
    shell,
    report,
    &dialog,
    which,
    ("an edge clicked before the dialog opened is taken over", 1),
  );
  chamfer_clicks(shell, input, report, (&dialog, front, right)).await;
}

/// Chamfer, Select off: real clicks fill the field, Ctrl+click adds and removes.
async fn chamfer_clicks(
  shell: &Shell,
  input: &RealInput,
  report: &Report,
  (dialog, front, right): (&Dialog, (f64, f64), (f64, f64)),
) {
  let which = ("Chamfer", dressup::EDGES);
  dialog.1.set_refs(dressup::EDGES, Vec::new());
  shell.viewport.selection().clear();
  sleep(300).await;
  input.click(right).await;
  sleep(200).await;
  count_check(
    shell,
    report,
    dialog,
    which,
    ("Select off: a real click on a top edge fills the edge field", 1),
  );
  // The preview of the first edge is showing: the dialog switches it off, and makes the click again by itself.
  input.click_with(front, CTRL).await;
  wait_for(|| field(dialog, dressup::EDGES).len() >= 2).await;
  count_check(
    shell,
    report,
    dialog,
    which,
    ("Select off: Ctrl+click on a second edge adds it", 2),
  );
  input.click_with(front, CTRL).await;
  sleep(200).await;
  let after = field(dialog, dressup::EDGES).len();
  report.borrow_mut().check(
    &format!("flow: Chamfer, Ctrl+click on an edge that is in the field takes it out (edges now {after}, wanted 1)"),
    after == 1,
  );
  input.key(ESCAPE).await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
}

/// The top face of the plate, as a window position (a point away from its edges).
fn top_face(shell: &Shell) -> Option<(f64, f64)> {
  world_pixel(shell, Vec3::new(PLATE.0 * 0.3, PLATE.1 * 0.3, PLATE.2))
}

/// Shell: a face clicked before the dialog opens is taken over (the only body is the body); then a real click.
async fn shell_dialog(shell: &Shell, input: &RealInput, report: &Report) {
  shell.viewport.selection().clear();
  let Some(top) = top_face(shell) else {
    report
      .borrow_mut()
      .check("flow: the plate is on the screen for Shell", false);
    return;
  };
  input.click(top).await;
  let Some(dialog) = open_with_keys(shell, input, "shell", KEY_T).await else {
    report
      .borrow_mut()
      .check("flow: Ctrl+Shift+T opens the Shell dialog (real keys)", false);
    return;
  };
  sleep(300).await;
  let which = ("Shell", shell::FACES);
  count_check(
    shell,
    report,
    &dialog,
    which,
    ("a face clicked before the dialog opened is taken over", 1),
  );
  dialog.1.set_refs(shell::FACES, Vec::new());
  shell.viewport.selection().clear();
  sleep(300).await;
  input.click(top).await;
  sleep(200).await;
  count_check(
    shell,
    report,
    &dialog,
    which,
    ("Select off: a real click on the top face fills the face field", 1),
  );
  let body = field(&dialog, shell::BODY);
  report.borrow_mut().check(
    &format!("flow: Shell, the body field holds the plate by itself ({body:?})"),
    body.len() == 1,
  );
  input.key(ESCAPE).await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
}

/// A sketch on the top face of the plate: the face is clicked, Sketch is started, the rectangle is drawn and finished.
async fn face_sketch(shell: &Shell, input: &RealInput, report: &Report) -> Option<StepId> {
  let plate_top = Vec3::new(PLATE.0 * 0.3, PLATE.1 * 0.3, PLATE.2);
  let rectangle = Shape::Rectangle((-10.0, -5.0), (10.0, 5.0));
  let what = "a sketch on the top face of the plate";
  make(shell, input, report, (what, Place::Face(plate_top), &[rectangle])).await
}

/// The window position of the middle of the face sketch's front edge (the sketch is 20 x 10 mm at the face's middle).
fn sketch_edge(shell: &Shell) -> Option<(f64, f64)> {
  world_pixel(shell, Vec3::new(PLATE.0 / 2.0, PLATE.1 / 2.0 - 5.0, PLATE.2))
}

/// The volumes of the bodies of the current model, smallest first.
pub(crate) fn volumes(shell: &Shell) -> Vec<f64> {
  let Some(model) = shell.session.model() else {
    return Vec::new();
  };
  let kernel = Kernel::lock();
  let mut found: Vec<f64> = model
    .bodies()
    .keys()
    .filter_map(|id| model.measure(&kernel, *id).ok().and_then(|measure| measure.volume))
    .collect();
  found.sort_by(f64::total_cmp);
  found
}

/// Extrude of the sketch on the face (AC-16.3, AC-16.6): a click on the sketch, then Extrude takes it.
async fn extrude_face_sketch(shell: &Shell, input: &RealInput, report: &Report, sketch: StepId) {
  shell.viewport.selection().clear();
  shell.viewport.settle_camera();
  sleep(300).await;
  let Some(edge) = sketch_edge(shell) else {
    report
      .borrow_mut()
      .check("flow: the sketch on the face is on the screen", false);
    return;
  };
  input.click(edge).await;
  let items = selected(shell);
  report.borrow_mut().check(
    &format!(
      "flow: a real click on the edge of the sketch on the face selects the sketch's geometry (selection: {items:?})"
    ),
    items.iter().any(|item| item.sketch() == Some(sketch.0)),
  );
  let Some(dialog) = open_with_keys(shell, input, "extrude", KEY_X).await else {
    report
      .borrow_mut()
      .check("flow: Ctrl+Shift+X opens the Extrude dialog for the face sketch", false);
    return;
  };
  sleep(300).await;
  let held = field(&dialog, PROFILE);
  let ours = held
    .iter()
    .all(|value| matches!(value, RefValue::Profile(profile) if profile.sketch == sketch));
  report.borrow_mut().check(
    &format!(
      "flow: Extrude takes over the clicked sketch on the face and fills its closed profile (field: {held:?}, \
      sketch {sketch:?})"
    ),
    !held.is_empty() && ours,
  );
  dialog.1.set_text(DISTANCE, "5 mm");
  let preview = ready(&dialog.1).await;
  let done = preview && commit(shell, &dialog.0, "extrude").await;
  let found = volumes(shell);
  let wanted = [20.0 * 10.0 * 5.0, f64::from(PLATE.0 * PLATE.1 * PLATE.2)];
  let right = found.len() == 2
    && found
      .iter()
      .zip(wanted)
      .all(|(found, wanted)| (found - wanted).abs() < 1.0);
  report.borrow_mut().check(
    &format!(
      "flow: Extrude of the sketch on the face makes a 20 x 10 x 5 mm solid next to the plate (preview {preview}, \
      committed {done}, volumes {found:.1?}, wanted {wanted:.1?})"
    ),
    right,
  );
  let steps = shell
    .session
    .document()
    .timeline()
    .iter()
    .filter(|step| matches!(step.kind, StepKind::Extrude(_)))
    .count();
  report.borrow_mut().check(
    &format!("flow: the document has {steps} extrusions (plate and the face solid)"),
    steps == 2,
  );
}

/// The part before this one leaves a new sketch open (it checks the grid button of the next sketch): Escape ends it.
async fn leave_open_tool(shell: &Shell, input: &RealInput, report: &Report) -> bool {
  for _ in 0..3 {
    if shell.tools.active_tool().is_none() {
      break;
    }
    input.key(ESCAPE).await;
    sleep(300).await;
  }
  let free = shell.tools.active_tool().is_none();
  report.borrow_mut().check(
    &format!(
      "flow: no tool is open before the modify dialogs (active tool {:?})",
      shell.tools.active_tool()
    ),
    free,
  );
  free
}

/// A click on the sketch's chip in the timeline selects the sketch; Extrude then takes it (AC-16.1, AC-16.2).
async fn chip_pick(shell: &Shell, input: &RealInput, report: &Report) {
  shell.viewport.selection().clear();
  let chip = crate::smoke_input::with_class(shell, "daidalos-step").and_then(|chip| centre(shell, &chip));
  let Some(chip) = chip else {
    report
      .borrow_mut()
      .check("flow: the timeline shows the sketch chip", false);
    return;
  };
  input.click(chip).await;
  sleep(200).await;
  let items = selected(shell);
  report.borrow_mut().check(
    &format!("flow: a real click on the sketch's chip in the timeline selects the sketch (selection: {items:?})"),
    matches!(items.as_slice(), [SelectionItem::Sketch { .. }]),
  );
  let Some(dialog) = open_with_keys(shell, input, "extrude", KEY_X).await else {
    report.borrow_mut().check(
      "flow: Ctrl+Shift+X opens the Extrude dialog for the sketch of the timeline",
      false,
    );
    return;
  };
  sleep(300).await;
  let held = field(&dialog, PROFILE);
  report.borrow_mut().check(
    &format!("flow: Extrude takes over the sketch selected in the timeline (profile field: {held:?})"),
    !held.is_empty(),
  );
  input.key(ESCAPE).await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
  shell.viewport.selection().clear();
  browser_pick(shell, report).await;
}

/// A pick of the sketch's row in the browser selects the sketch too.
async fn browser_pick(shell: &Shell, report: &Report) {
  let sketch = shell
    .session
    .document()
    .timeline()
    .iter()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))
    .map(|step| step.id);
  let Some(sketch) = sketch else {
    return;
  };
  shell.browser_panel.pick_row(&crate::session::RowKey::Step(sketch));
  sleep(200).await;
  let items = selected(shell);
  report.borrow_mut().check(
    &format!("flow: a pick of the sketch's row in the browser selects the sketch (selection: {items:?})"),
    items == [SelectionItem::Sketch { sketch: sketch.0 }],
  );
  shell.viewport.selection().clear();
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  if !leave_open_tool(shell, input, report).await {
    return;
  }
  chip_pick(shell, input, report).await;
  chamfer(shell, input, report).await;
  shell_dialog(shell, input, report).await;
  if let Some(sketch) = face_sketch(shell, input, report).await {
    extrude_face_sketch(shell, input, report, sketch).await;
    every_tool(shell, input, report).await;
  }
}

/// The plate and the block are there: the sketch picks, then every tool of AC-17.5 with real clicks.
async fn every_tool(shell: &Shell, input: &RealInput, report: &Report) {
  crate::smoke_flow_sweeps::profile_picks((shell, input, report)).await;
  crate::smoke_flow_picks::run(shell, input, report).await;
  crate::smoke_flow_edit::run(shell, input, report).await;
  crate::smoke_flow_origin::run(shell, input, report).await;
  crate::smoke_flow_handles::run(shell, input, report).await;
  crate::smoke_flow_attack_handles::run(shell, input, report).await;
  crate::smoke_flow_sweeps::sweep_and_loft((shell, input, report)).await;
  crate::smoke_flow_groups::run(shell, input, report).await;
}
