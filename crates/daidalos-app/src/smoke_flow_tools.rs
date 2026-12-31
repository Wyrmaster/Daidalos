//! The tool dialogs of the flow part (T-68, AC-16.2, AC-17.1, AC-17.5): Extrude and Fillet opened with the real
//! accelerator keys, and the picks made with real pointer clicks, with the field's "Select" toggle off and then on
//! (a real click on the toggle). Every check says what the field held afterwards.

use daidalos_model::document::{ProfileRef, StepKind};
use glam::Vec3;
use gtk::prelude::*;

use crate::forms::dressup;
use crate::forms::extrude::{DISTANCE, PROFILE};
use crate::forms::field::RefValue;
use crate::smoke::{Report, sleep};
use crate::smoke_features::{Dialog, commit, ready};
use crate::smoke_flow::{CTRL, ESCAPE, SHIFT, selected, world_pixel};
use crate::smoke_input::{RealInput, centre};
use crate::smoke_panels::wait_for;
use crate::window::Shell;

/// X keysyms of the letters of the accelerators (Ctrl+Shift+X is Extrude, Ctrl+Shift+F is Fillet).
pub(crate) const KEY_X: u32 = 0x78;
const KEY_F: u32 = 0x66;
/// The plate of the scenario: 40 x 20 mm, 5 mm high.
pub(crate) const PLATE: (f32, f32, f32) = (40.0, 20.0, 5.0);

/// Opens a tool with its accelerator keys (Ctrl+Shift+key); the dialog is the properties panel's form.
pub(crate) async fn open_with_keys(shell: &Shell, input: &RealInput, tool: &'static str, key: u32) -> Option<Dialog> {
  open_with(shell, input, tool, (&[CTRL, SHIFT], key)).await
}

/// Opens a tool with its accelerator: the modifiers and the key.
pub(crate) async fn open_with(
  shell: &Shell,
  input: &RealInput,
  tool: &'static str,
  (modifiers, key): (&[u32], u32),
) -> Option<Dialog> {
  input.chord(modifiers, key).await;
  wait_for(|| shell.tools.active_tool() == Some(tool)).await;
  wait_for(|| shell.tools.form_panel().is_some()).await;
  Some((shell.tools.form_panel()?, shell.tools.form()?))
}

/// The references a field holds.
pub(crate) fn field(dialog: &Dialog, id: &str) -> Vec<RefValue> {
  dialog.1.values().refs(id).to_vec()
}

/// Whether the field's "Select" toggle is on.
pub(crate) fn toggle_on(dialog: &Dialog, id: &str) -> Option<bool> {
  dialog.0.select_toggle(id).map(|toggle| toggle.is_active())
}

/// A real click on the field's "Select" toggle.
pub(crate) async fn click_toggle(shell: &Shell, input: &RealInput, dialog: &Dialog, id: &str) -> bool {
  let at = dialog
    .0
    .select_toggle(id)
    .and_then(|toggle| centre(shell, toggle.upcast_ref()));
  match at {
    Some(at) => input.click(at).await,
    None => false,
  }
}

/// The profile of the finished sketch, as the field stores it.
pub(crate) fn sketch_profile(shell: &Shell) -> Option<RefValue> {
  let step = shell
    .session
    .document()
    .timeline()
    .iter()
    .rev()
    .find(|step| matches!(step.kind, StepKind::Sketch(_)))?
    .id;
  let model = shell.session.model()?;
  let profile = model.sketch_output(step)?.profiles.first()?.id.value();
  Some(RefValue::Profile(ProfileRef { sketch: step, profile }))
}

/// A real click inside the sketch with the dialog open; what the field holds afterwards.
async fn pick_into_profile(shell: &Shell, input: &RealInput, report: &Report, dialog: &Dialog, when: &str) {
  let inside = world_pixel(shell, Vec3::new(PLATE.0 / 2.0, PLATE.1 / 2.0, 0.0));
  let Some(inside) = inside else {
    report
      .borrow_mut()
      .check("flow: the sketch is on the screen behind the Extrude dialog", false);
    return;
  };
  input.click(inside).await;
  sleep(200).await;
  let (held, items) = (field(dialog, PROFILE), selected(shell));
  report.borrow_mut().check(
    &format!(
      "flow: Extrude, {when}: a real click inside the sketch fills the profile field (field: {held:?}; \
      selection: {items:?}; select toggle: {:?}; viewport mode {:?})",
      toggle_on(dialog, PROFILE),
      shell.viewport.mode()
    ),
    !held.is_empty(),
  );
}

/// The Extrude dialog: what a selection made before it opens does, and what a click does with Select off and on.
async fn extrude_dialog(shell: &Shell, input: &RealInput, report: &Report) -> Option<Dialog> {
  let before = selected(shell);
  let Some(dialog) = open_with_keys(shell, input, "extrude", KEY_X).await else {
    report
      .borrow_mut()
      .check("flow: Ctrl+Shift+X opens the Extrude dialog (real keys)", false);
    return None;
  };
  let taken = field(&dialog, PROFILE);
  report.borrow_mut().check(
    &format!(
      "flow: Extrude opened with the keys fills the only profile of the sketch by itself (not a take-over: \
      selection before: {before:?}; profile field: {taken:?}; select toggle on: {:?})",
      toggle_on(&dialog, PROFILE)
    ),
    !taken.is_empty(),
  );
  // The dialog fills the only profile by itself; the field is emptied (setup) so that the clicks are what fills it.
  dialog.1.set_refs(PROFILE, Vec::new());
  sleep(300).await;
  pick_into_profile(shell, input, report, &dialog, "Select off").await;
  let pressed = click_toggle(shell, input, &dialog, PROFILE).await;
  sleep(200).await;
  report.borrow_mut().check(
    &format!(
      "flow: a real click on the profile field's Select toggle turns it on (clicked: {pressed}, on: {:?})",
      toggle_on(&dialog, PROFILE)
    ),
    toggle_on(&dialog, PROFILE) == Some(true),
  );
  // The Select-off click left the profile in the viewport selection; with Select on a click on it would toggle it off.
  // Emptied (setup), so that this click is what fills the field.
  shell.viewport.selection().clear();
  sleep(200).await;
  pick_into_profile(shell, input, report, &dialog, "Select on").await;
  Some(dialog)
}

/// Extrude 5 mm of the profile the last real click picked (AC-16.6: the plate is the result of the picks), then the
/// dialog is done; the solid is measured.
async fn make_plate(shell: &Shell, input: &RealInput, dialog: Dialog, report: &Report) -> bool {
  let held = field(&dialog, PROFILE);
  let ours = sketch_profile(shell).is_some_and(|profile| held == [profile]);
  report.borrow_mut().check(
    &format!("flow: the profile of the sketch on the XY plane is in the dialog by real clicks (field: {held:?})"),
    ours,
  );
  dialog.0.set_select(PROFILE, false);
  dialog.1.set_text(DISTANCE, "5 mm");
  let preview = ready(&dialog.1).await;
  crate::smoke_flow_handles::drag_the_arrow((shell, input, report), &dialog).await;
  dialog.1.set_text(DISTANCE, "5 mm");
  let preview = preview && ready(&dialog.1).await;
  let done = ours && preview && commit(shell, &dialog.0, "extrude").await;
  // Auto-fit view is off, so the plate does not bring the view: the owner's Fit command does.
  shell.viewport.fit_all(false);
  let found = crate::smoke_flow_modify::volumes(shell);
  let wanted = f64::from(PLATE.0 * PLATE.1 * PLATE.2);
  report.borrow_mut().check(
    &format!(
      "flow: Extrude of the clicked sketch on the XY plane makes the 40 x 20 x 5 mm plate (preview {preview}, \
      committed {done}, volumes {found:.1?}, wanted [{wanted:.1}])"
    ),
    done && found.len() == 1 && (found[0] - wanted).abs() < 1.0,
  );
  done
}

/// The window position of the middle of the plate's front top edge, and of its right top edge.
fn top_edges(shell: &Shell) -> Option<[(f64, f64); 2]> {
  shell.viewport.settle_camera();
  let front = world_pixel(shell, Vec3::new(PLATE.0 / 2.0, 0.0, PLATE.2))?;
  let right = world_pixel(shell, Vec3::new(PLATE.0, PLATE.1 / 2.0, PLATE.2))?;
  Some([front, right])
}

/// What the Edges field holds, as one check.
fn edges_check(shell: &Shell, report: &Report, dialog: &Dialog, what: &str, wanted: usize) {
  let (held, items) = (field(dialog, dressup::EDGES), selected(shell));
  report.borrow_mut().check(
    &format!(
      "flow: Fillet, {what} (field: {} edges, wanted at least {wanted}; selection: {items:?}; select \
      toggle: {:?}; viewport mode {:?})",
      held.len(),
      toggle_on(dialog, dressup::EDGES),
      shell.viewport.mode()
    ),
    held.len() >= wanted,
  );
}

/// Clicks on the plate's edges with the dialog open: Select off, then on (a real click on the toggle), then Ctrl.
async fn fillet_picks(
  shell: &Shell,
  input: &RealInput,
  report: &Report,
  (dialog, front, right): (&Dialog, (f64, f64), (f64, f64)),
) {
  dialog.1.set_refs(dressup::EDGES, Vec::new());
  input.click(right).await;
  sleep(200).await;
  edges_check(
    shell,
    report,
    dialog,
    "Select off: a real click on a top edge fills the edge field",
    1,
  );
  // Setup, not a pick: the field and the selection are emptied so that the next click is what fills the field.
  dialog.1.set_refs(dressup::EDGES, Vec::new());
  shell.viewport.selection().clear();
  click_toggle(shell, input, dialog, dressup::EDGES).await;
  sleep(200).await;
  input.click(front).await;
  sleep(200).await;
  edges_check(
    shell,
    report,
    dialog,
    "Select on: a real click on a top edge fills the edge field",
    1,
  );
  input.click_with(right, CTRL).await;
  sleep(200).await;
  edges_check(
    shell,
    report,
    dialog,
    "Select on: Ctrl+click on a second top edge adds it",
    2,
  );
}

/// Fillet: an edge clicked before the dialog opens, then the clicks with the dialog open.
async fn fillet_dialog(shell: &Shell, input: &RealInput, report: &Report) {
  sleep(300).await;
  let Some([front, right]) = top_edges(shell) else {
    report.borrow_mut().check("flow: the plate is on the screen", false);
    return;
  };
  input.click(front).await;
  let before = selected(shell);
  let Some(dialog) = open_with_keys(shell, input, "fillet", KEY_F).await else {
    report
      .borrow_mut()
      .check("flow: Ctrl+Shift+F opens the Fillet dialog (real keys)", false);
    return;
  };
  sleep(300).await;
  let what = format!("an edge clicked before the dialog opened is taken over (selection before: {before:?})");
  edges_check(shell, report, &dialog, &what, 1);
  fillet_picks(shell, input, report, (&dialog, front, right)).await;
  input.key(ESCAPE).await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  if let Some(dialog) = extrude_dialog(shell, input, report).await
    && make_plate(shell, input, dialog, report).await
  {
    fillet_dialog(shell, input, report).await;
  }
}
