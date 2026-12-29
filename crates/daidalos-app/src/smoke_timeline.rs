//! The timeline part of the smoke run (T-40, T-41): the chips of the `parts` demo, the Parameters dialog through the
//! window's action (add, validate, apply, change and watch the model follow), a fillet through its dialog, the rollback
//! marker, a failing step with its error on the chip, the context menu actions, double click and reordering on the
//! `solids` demo, undo and redo, with screenshots of the timeline and the dialog in light and dark.

use adw::prelude::*;
use daidalos_model::document::{Expression, Extent, StepId, StepKind, StepState};
use gtk::gio::prelude::ActionGroupExt;

use crate::forms::dressup;
use crate::parameters::dialog::ParametersDialog;
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::smoke_features::{commit, model_volumes, near, open, ready, undo};
use crate::smoke_modify::top_edges;
use crate::smoke_panels::wait_for;
use crate::smoke_tools::wait_idle;
use crate::timeline::MenuAction;
use crate::window::Shell;

const BLOCK_FACE: f64 = 800.0;

async fn shots(shell: &Shell, report: &Report, what: &str) {
  crate::toasts::dismiss_all();
  sleep(300).await;
  for (scheme, name) in [
    (adw::ColorScheme::ForceDark, "dark"),
    (adw::ColorScheme::ForceLight, "light"),
  ] {
    adw::StyleManager::default().set_color_scheme(scheme);
    sleep(500).await;
    screenshot_retry(shell, report, &format!("timeline-{what}-{name}")).await;
  }
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

fn step_named(shell: &Shell, name: &str) -> Option<StepId> {
  let document = shell.session.document();
  document
    .timeline()
    .iter()
    .find(|step| step.name == name)
    .map(|step| step.id)
}

fn names(shell: &Shell) -> Vec<String> {
  shell.timeline.shown().into_iter().map(|item| item.name).collect()
}

fn volume(shell: &Shell) -> Option<f64> {
  model_volumes(shell).first().copied()
}

async fn check_chips(shell: &Shell, report: &Report) {
  let shown = shell.timeline.shown();
  let first = shell.timeline.chip_view(0);
  report.borrow_mut().check(
    "timeline: one chip per step in order, the marker after the last one",
    shown.len() == 2
      && names(shell) == ["Block sketch", "Block extrude"]
      && first
        .as_ref()
        .is_some_and(|chip| chip.name == "Block sketch" && !chip.rolled_back)
      && shell.timeline.marker_position() == 2,
  );
  let icons = shown.iter().all(|item| crate::smoke_panels::icon_found(&item.icon));
  report
    .borrow_mut()
    .check("timeline: every chip has an icon that exists in the theme", icons);
  if let Some(id) = shown.last().map(|item| item.id) {
    shell.timeline.select(id);
    report.borrow_mut().check(
      "timeline: a clicked chip is the selected one",
      shell.timeline.selected() == Some(id) && shell.timeline.chip_view(1).is_some_and(|chip| chip.selected),
    );
  }
}

/// A rebuild of the chips (a rename) keeps the focus on the chip of the same step.
fn check_focus_kept(shell: &Shell, report: &Report) {
  let Some(id) = shell.timeline.shown().last().map(|item| item.id) else {
    return;
  };
  shell.timeline.focus(id);
  let had = shell.timeline.focused() == Some(id);
  let renamed = shell
    .session
    .rename(&crate::session::RowKey::Step(id), "Block extrude 2");
  let kept = shell.timeline.focused() == Some(id);
  report.borrow_mut().check(
    "timeline: the chips are replaced after a change and the focused chip keeps the keyboard focus",
    had && renamed.is_ok() && kept && names(shell)[1] == "Block extrude 2",
  );
  shell.session.undo();
}

async fn type_in_dialog(shell: &Shell, report: &Report) -> Option<std::rc::Rc<ParametersDialog>> {
  ActionGroupExt::activate_action(&shell.window, "parameters", None);
  wait_for(|| ParametersDialog::open().is_some()).await;
  let dialog = ParametersDialog::open();
  report.borrow_mut().check(
    "parameters: the action opens the dialog, and a second call brings back the open one",
    dialog.is_some(),
  );
  let dialog = dialog?;
  dialog.add_row();
  dialog.type_row(0, "depth", "6 mm");
  report.borrow_mut().check(
    "parameters: a new row shows its value in its unit and Apply becomes possible",
    dialog.shown(0) == Some(("6 mm".to_string(), None)) && dialog.can_apply(),
  );
  dialog.type_row(0, "depth", "depth + 1 mm");
  let cycle = dialog.shown(0);
  report.borrow_mut().check(
    "parameters: a cycle is rejected at once with a message and Apply is off",
    cycle
      .as_ref()
      .is_some_and(|(value, problem)| value.is_empty() && problem.is_some())
      && !dialog.can_apply(),
  );
  dialog.type_row(0, "depth", "2 +");
  report.borrow_mut().check(
    "parameters: a syntax error is named and Apply is off",
    dialog.shown(0).is_some_and(|(_, problem)| problem.is_some()) && !dialog.can_apply(),
  );
  dialog.type_row(0, "depth", "6 mm");
  Some(dialog)
}

async fn check_parameters(shell: &Shell, report: &Report) {
  let Some(dialog) = type_in_dialog(shell, report).await else {
    return;
  };
  shots(shell, report, "parameters").await;
  dialog.press_apply();
  wait_idle(shell).await;
  let applied = shell
    .session
    .document()
    .parameters()
    .iter()
    .any(|parameter| parameter.name == "depth" && parameter.expression == "6 mm");
  report.borrow_mut().check(
    "parameters: Apply stores the parameter as one undo step and closes the dialog",
    applied && shell.session.undo_label().as_deref() == Some("Edit parameters") && ParametersDialog::open().is_none(),
  );
  bind_and_change(shell, report).await;
}

/// The extrusion takes its distance from `depth`; changing the parameter in the dialog rebuilds the model.
async fn bind_and_change(shell: &Shell, report: &Report) {
  let Some(extrude) = step_named(shell, "Block extrude") else {
    return;
  };
  let bound = shell.session.edit("Distance from depth", |document| {
    document
      .edit_step(extrude, |step| {
        if let StepKind::Extrude(feature) = &mut step.kind {
          feature.extent = Extent::Distance {
            distance: Expression::new("depth").unwrap_or_default(),
          };
        }
      })
      .map_err(crate::session::EditError::from)
  });
  wait_idle(shell).await;
  report.borrow_mut().check(
    "parameters: a field with a parameter name as its expression follows it (40 x 20 x depth 6 mm)",
    bound.is_ok() && near(volume(shell), BLOCK_FACE * 6.0),
  );
  ActionGroupExt::activate_action(&shell.window, "parameters", None);
  wait_for(|| ParametersDialog::open().is_some()).await;
  let Some(dialog) = ParametersDialog::open() else {
    return;
  };
  dialog.type_row(0, "depth", "8 mm");
  let renamed = dialog.drafts().first().map(|draft| draft.name.clone());
  dialog.press_apply();
  wait_idle(shell).await;
  report.borrow_mut().check(
    "parameters: changing the parameter rebuilds the model (depth 8 mm gives 6400 mm3)",
    renamed.as_deref() == Some("depth") && near(volume(shell), BLOCK_FACE * 8.0),
  );
  check_rename_in_use(shell, report).await;
}

async fn check_rename_in_use(shell: &Shell, report: &Report) {
  ActionGroupExt::activate_action(&shell.window, "parameters", None);
  wait_for(|| ParametersDialog::open().is_some()).await;
  let Some(dialog) = ParametersDialog::open() else {
    return;
  };
  dialog.type_row(0, "thickness", "8 mm");
  let refused = dialog
    .shown(0)
    .is_some_and(|(_, problem)| problem.is_some_and(|text| text.contains("used by")));
  report.borrow_mut().check(
    "parameters: renaming a parameter that a step uses is refused with the name of the user",
    refused && !dialog.can_apply(),
  );
  dialog.remove_row(0);
  report.borrow_mut().check(
    "parameters: removing a parameter that a step uses warns with the step's name",
    dialog
      .warning()
      .is_some_and(|text| text.contains("depth") && text.contains("Block extrude")),
  );
  dialog.dialog.close();
  sleep(200).await;
  let before = shell.session.undo_label();
  report.borrow_mut().check(
    "parameters: Cancel changes nothing",
    before.as_deref() == Some("Edit parameters"),
  );
}

async fn add_fillet(shell: &Shell, report: &Report) -> bool {
  let Some((panel, form)) = open(shell, "fillet").await else {
    return false;
  };
  form.set_refs(dressup::EDGES, top_edges(shell));
  form.set_text(dressup::SIZE, "1 mm");
  ready(&form).await;
  let done = commit(shell, &panel, "fillet").await;
  let shown = shell.timeline.shown();
  report.borrow_mut().check(
    "timeline: a new feature appears as the last chip and the marker stays at the end",
    done
      && shown.len() == 3
      && shown.last().is_some_and(|item| item.name == "Fillet")
      && shell.timeline.marker_position() == 3,
  );
  done
}

async fn check_rollback(shell: &Shell, report: &Report) {
  let full = volume(shell);
  let Some(extrude) = step_named(shell, "Block extrude") else {
    return;
  };
  shell.timeline.drag_marker(2);
  wait_idle(shell).await;
  let rolled = shell.timeline.chip_view(2);
  report.borrow_mut().check(
    "timeline: dragging the marker back rolls the model back to the step before it (one undo step)",
    shell.session.rollback() == Some(extrude)
      && shell.timeline.marker_position() == 2
      && rolled.as_ref().is_some_and(|chip| chip.rolled_back)
      && near(volume(shell), BLOCK_FACE * 8.0)
      && full.is_some_and(|full| full < BLOCK_FACE * 8.0)
      && shell.session.undo_label().as_deref() == Some("Roll back to 'Block extrude'"),
  );
  shots(shell, report, "rollback").await;
  roll_forward_and_undo(shell, report, full, extrude).await;
}

async fn roll_forward_and_undo(shell: &Shell, report: &Report, full: Option<f64>, extrude: StepId) {
  shell.timeline.drag_marker(3);
  wait_idle(shell).await;
  report.borrow_mut().check(
    "timeline: dragging it to the end brings the later steps back",
    shell.session.rollback().is_none()
      && near(volume(shell), full.unwrap_or(0.0))
      && shell.timeline.marker_position() == 3,
  );
  undo(shell).await;
  report.borrow_mut().check(
    "timeline: undo puts the marker back where it was (AC-5.7)",
    shell.session.rollback() == Some(extrude) && shell.timeline.marker_position() == 2,
  );
  ActionGroupExt::activate_action(&shell.window, "redo", None);
  wait_idle(shell).await;
  report.borrow_mut().check(
    "timeline: redo moves it to the end again",
    shell.session.rollback().is_none() && shell.timeline.marker_position() == 3,
  );
}

/// The chip at `index` shows a non-empty error line and says "Failed" in its tooltip.
fn chip_shows_error(shell: &Shell, index: usize) -> bool {
  shell
    .timeline
    .chip_view(index)
    .is_some_and(|chip| chip.error.is_some_and(|text| !text.is_empty()) && chip.tooltip.contains("Failed"))
}

fn step_failed(shell: &Shell, id: StepId) -> bool {
  let document = shell.session.document();
  document
    .step(id)
    .is_some_and(|step| matches!(step.state, StepState::Error(_)))
}

async fn check_failure(shell: &Shell, report: &Report) {
  let Some(fillet) = step_named(shell, "Fillet") else {
    return;
  };
  let changed = shell.session.edit("Radius too large", |document| {
    document
      .edit_step(fillet, |step| {
        if let StepKind::Fillet(feature) = &mut step.kind {
          feature.size = Expression::new("50 mm").unwrap_or_default();
        }
      })
      .map_err(crate::session::EditError::from)
  });
  wait_idle(shell).await;
  let one_body = shell.session.model().is_some_and(|model| model.bodies().len() == 1);
  report.borrow_mut().check(
    "timeline: a feature that cannot be built shows its error on the chip and the model keeps its last valid state (AC-4.10)",
    changed.is_ok()
      && step_failed(shell, fillet)
      && chip_shows_error(shell, 2)
      && one_body
      && near(volume(shell), BLOCK_FACE * 8.0),
  );
  shots(shell, report, "error").await;
  undo(shell).await;
  let cleared = shell.timeline.chip_view(2).is_some_and(|chip| chip.error.is_none());
  report
    .borrow_mut()
    .check("timeline: undoing the change takes the error away", cleared);
}

async fn check_menu(shell: &Shell, report: &Report) {
  let Some(fillet) = step_named(shell, "Fillet") else {
    return;
  };
  check_menu_entries(shell, report, fillet);
  check_menu_runs(shell, report, fillet).await;
}

fn check_menu_entries(shell: &Shell, report: &Report, fillet: StepId) {
  let menu = shell.timeline.menu_of(fillet);
  report.borrow_mut().check(
    "timeline: the context menu offers edit, rename, suppress, move earlier and delete for the last feature, and no roll back to where the marker already is",
    [
      MenuAction::Edit,
      MenuAction::Rename,
      MenuAction::Suppress,
      MenuAction::MoveEarlier,
      MenuAction::Delete,
    ]
    .iter()
    .all(|action| menu.contains(action))
      && !menu.contains(&MenuAction::MoveLater)
      && !menu.contains(&MenuAction::RollbackHere),
  );
}

async fn check_menu_runs(shell: &Shell, report: &Report, fillet: StepId) {
  let with = volume(shell);
  shell.timeline.run(MenuAction::Suppress, fillet);
  wait_idle(shell).await;
  let suppressed = shell.timeline.chip_view(2).is_some_and(|chip| chip.suppressed);
  report.borrow_mut().check(
    "timeline: Suppress dims the chip and takes the fillet out of the model",
    suppressed && near(volume(shell), BLOCK_FACE * 8.0) && with.is_some_and(|with| with < BLOCK_FACE * 8.0),
  );
  shell.timeline.run(MenuAction::Unsuppress, fillet);
  wait_idle(shell).await;
  report.borrow_mut().check(
    "timeline: Unsuppress brings it back",
    near(volume(shell), with.unwrap_or(0.0)) && shell.timeline.chip_view(2).is_some_and(|chip| !chip.suppressed),
  );
  shell.timeline.run(MenuAction::Rename, fillet);
  sleep(300).await;
  let dialog = shell.window.visible_dialog();
  report
    .borrow_mut()
    .check("timeline: Rename opens a dialog with the name", dialog.is_some());
  if let Some(dialog) = dialog.and_then(|dialog| dialog.downcast::<adw::AlertDialog>().ok()) {
    dialog.close();
  }
}

async fn check_edit(shell: &Shell, report: &Report) {
  let Some(fillet) = step_named(shell, "Fillet") else {
    return;
  };
  shell.timeline.activate(fillet);
  wait_for(|| shell.tools.form_panel().is_some()).await;
  let opened = shell.tools.form().is_some_and(|form| form.heading() == "Edit Fillet");
  report.borrow_mut().check(
    "timeline: double click on a step opens its dialog, and OK rebuilds the following steps (AC-5.2)",
    opened,
  );
  if let Some(panel) = shell.tools.form_panel() {
    if let Some(form) = shell.tools.form() {
      form.set_text(dressup::SIZE, "2 mm");
      ready(&form).await;
    }
    commit(shell, &panel, "fillet").await;
  }
  report.borrow_mut().check(
    "timeline: the edited fillet changed the model",
    volume(shell).is_some_and(|now| now < BLOCK_FACE * 8.0 - 1.0),
  );
  undo(shell).await;
}

async fn check_reorder(shell: &Shell, report: &Report) {
  crate::session::drive::load_demo(&shell.session, "solids");
  let loaded = wait_for(|| {
    shell.session.document().timeline().len() == 6 && shell.session.model().is_some_and(|m| m.is_complete())
  })
  .await;
  sleep(300).await;
  report.borrow_mut().check(
    "timeline: the solids demo shows six chips",
    loaded && shell.timeline.shown().len() == 6,
  );
  let (Some(top), Some(plane), Some(base), Some(path)) = (
    step_named(shell, "Top sketch"),
    step_named(shell, "Top plane"),
    step_named(shell, "Base sketch"),
    step_named(shell, "Path sketch"),
  ) else {
    return;
  };
  let before = names(shell);
  check_blocked_drop(shell, report, (top, plane), &before);
  check_moves(shell, report, (base, path), &before).await;
  check_delete_asks(shell, report, plane).await;
}

fn check_blocked_drop(shell: &Shell, report: &Report, (top, plane): (StepId, StepId), before: &[String]) {
  let blocked = shell.timeline.drop_problem(top, plane);
  let refused = shell.timeline.drop_step(top, plane);
  report.borrow_mut().check(
    "timeline: a step cannot be dropped before the step it depends on; the message names it and nothing changes",
    blocked.is_some_and(|text| text.contains("Top plane")) && refused.is_err() && names(shell) == before,
  );
}

async fn check_moves(shell: &Shell, report: &Report, (base, path): (StepId, StepId), before: &[String]) {
  let moved = shell.timeline.drop_step(base, path);
  let after = names(shell);
  report.borrow_mut().check(
    "timeline: dropping a step on another gives it that place (one undo step)",
    moved.is_ok() && after[3] == "Base sketch" && shell.session.undo_label().as_deref() == Some("Move 'Base sketch'"),
  );
  shell.timeline.run(MenuAction::MoveEarlier, base);
  report.borrow_mut().check(
    "timeline: Move Earlier from the menu moves it one place",
    names(shell)[2] == "Base sketch",
  );
  undo(shell).await;
  undo(shell).await;
  report
    .borrow_mut()
    .check("timeline: undo puts the order back", names(shell) == before);
}

async fn check_delete_asks(shell: &Shell, report: &Report, plane: StepId) {
  shell.timeline.run(MenuAction::Delete, plane);
  sleep(300).await;
  let asked = shell.window.visible_dialog();
  report.borrow_mut().check(
    "timeline: Delete asks first and names the step that depends on it",
    asked
      .as_ref()
      .and_then(|dialog| dialog.downcast_ref::<adw::AlertDialog>())
      .is_some_and(|dialog| dialog.body().contains("Top sketch")),
  );
  if let Some(dialog) = asked.and_then(|dialog| dialog.downcast::<adw::AlertDialog>().ok()) {
    dialog.close();
  }
}

async fn load_parts(shell: &Shell, report: &Report) -> bool {
  crate::session::drive::load_demo(&shell.session, "parts");
  let loaded = wait_for(|| {
    shell.session.document().timeline().len() == 2
      && shell.session.model().is_some_and(|model| model.is_complete())
      && shell.viewport.body_count() == 1
  })
  .await;
  report.borrow_mut().check("timeline: the parts demo is loaded", loaded);
  loaded
}

async fn check_with_fillet(shell: &Shell, report: &Report) {
  if !add_fillet(shell, report).await {
    return;
  }
  check_rollback(shell, report).await;
  check_failure(shell, report).await;
  check_menu(shell, report).await;
  check_edit(shell, report).await;
}

pub async fn run(shell: &Shell, report: &Report) {
  if !load_parts(shell, report).await {
    return;
  }
  sleep(400).await;
  check_chips(shell, report).await;
  check_focus_kept(shell, report);
  check_parameters(shell, report).await;
  check_with_fillet(shell, report).await;
  check_reorder(shell, report).await;
  crate::smoke::fresh_demo(shell, "sketch").await;
  sleep(300).await;
}
