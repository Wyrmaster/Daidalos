//! The feature dialogs part of the smoke run (T-38): Revolve, Sweep, Loft, Combine and the complete Extrude dialog on the
//! `solids` demo, through the window's own actions: each dialog opens, takes its values, shows a preview body with the
//! analytic volume, commits one undo step with OK and goes with undo; a kernel error shows inline and, committed through
//! the race path, stays on the step; editing a step switches an extrusion between New body and Join in one undo step.
//! Screenshots of the Revolve, Loft (with its list) and Combine dialogs in light and dark.

use std::f64::consts::PI;
use std::rc::Rc;

use adw::prelude::*;
use daidalos_kernel::Kernel;
use daidalos_model::document::{AxisRef, LoftMode, OriginAxis, PlaneRef, StepId, StepKind};
use gtk::gio::prelude::ActionGroupExt;

use crate::forms::field::{RefKind, RefValue};
use crate::forms::preview::PreviewStatus;
use crate::forms::profiles::profiles_of;
use crate::forms::session::FormSession;
use crate::forms::widgets::FormPanel;
use crate::forms::{combine, extrude, loft, operation, revolve, sweep};
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::smoke_panels::{icon_found, wait_for};
use crate::smoke_tools::{press_escape, wait_idle};
use crate::tools::tool::ToolState;
use crate::window::Shell;

pub(crate) type Dialog = (Rc<FormPanel>, Rc<FormSession>);

pub(crate) async fn open(shell: &Shell, id: &str) -> Option<Dialog> {
  ActionGroupExt::activate_action(&shell.window, &format!("tool-{id}"), None);
  wait_for(|| shell.tools.form_panel().is_some()).await;
  Some((shell.tools.form_panel()?, shell.tools.form()?))
}

pub(crate) fn profile(shell: &Shell, sketch: &str) -> RefValue {
  let document = shell.session.document();
  let found = profiles_of(&document)
    .into_iter()
    .find(|info| info.sketch_name == sketch);
  RefValue::Profile(found.expect("a profile of the demo sketch").reference)
}

pub(crate) fn candidate(form: &FormSession, field: &str, kind: RefKind, name: &str) -> RefValue {
  let found = form
    .candidates(field, kind)
    .into_iter()
    .find(|(label, _)| label.starts_with(name));
  found.unwrap_or_else(|| panic!("no candidate '{name}' for {field}")).1
}

pub(crate) async fn ready(form: &FormSession) -> bool {
  wait_for(|| matches!(form.preview_status(), PreviewStatus::Ready)).await
}

pub(crate) fn preview_volume(form: &FormSession) -> Option<f64> {
  let model = form.preview_model()?;
  let kernel = Kernel::lock();
  let id = *model.bodies().keys().next()?;
  model.measure(&kernel, id).ok()?.volume
}

pub(crate) fn model_volumes(shell: &Shell) -> Vec<f64> {
  let Some(model) = shell.session.model() else {
    return Vec::new();
  };
  let kernel = Kernel::lock();
  model
    .bodies()
    .keys()
    .filter_map(|id| model.measure(&kernel, *id).ok()?.volume)
    .collect()
}

pub(crate) fn near(value: Option<f64>, expected: f64) -> bool {
  value.is_some_and(|value| (value - expected).abs() < 1e-3 * expected.max(1.0))
}

async fn shots(shell: &Shell, report: &Report, what: &str) {
  crate::toasts::dismiss_all();
  sleep(300).await;
  for (scheme, name) in [
    (adw::ColorScheme::ForceDark, "dark"),
    (adw::ColorScheme::ForceLight, "light"),
  ] {
    adw::StyleManager::default().set_color_scheme(scheme);
    sleep(500).await;
    screenshot_retry(shell, report, &format!("features-{what}-{name}")).await;
  }
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

pub(crate) async fn commit(shell: &Shell, panel: &FormPanel, tool: &'static str) -> bool {
  panel.press_ok();
  let done = wait_for(|| shell.tools.last_end() == Some((tool, ToolState::Committed))).await;
  wait_idle(shell).await;
  done
}

pub(crate) async fn undo(shell: &Shell) {
  ActionGroupExt::activate_action(&shell.window, "undo", None);
  wait_idle(shell).await;
}

pub(crate) async fn escape(shell: &Shell) {
  press_escape(shell);
  wait_for(|| shell.tools.active_tool().is_none()).await;
}

pub(crate) fn y_axis() -> RefValue {
  RefValue::Axis(AxisRef::Origin { axis: OriginAxis::Y })
}

fn check_registered(shell: &Shell, report: &Report) {
  let enabled = |id: &str| {
    shell
      .window
      .lookup_action(&format!("tool-{id}"))
      .is_some_and(|action| action.is_enabled())
  };
  let icons = ["revolve", "sweep", "loft", "combine"]
    .into_iter()
    .all(|name| icon_found(&format!("daidalos-{name}-symbolic")));
  report.borrow_mut().check(
    "features: Revolve, Sweep, Loft and Combine are in the Create/Edit menu with icons; Combine needs two bodies",
    enabled("revolve") && enabled("sweep") && enabled("loft") && !enabled("combine") && icons,
  );
  let wanted = gtk::accelerator_parse("<Ctrl><Shift>x");
  let found = shell.window.application().and_then(|app| {
    app
      .accels_for_action("win.tool-extrude")
      .first()
      .map(gtk::accelerator_parse)
  });
  report.borrow_mut().check(
    "features: Extrude's accelerator is Ctrl+Shift+X (Ctrl+Shift+E belongs to IBus)",
    wanted.is_some() && found == Some(wanted),
  );
}

/// Another tool's action (what its accelerator triggers) over a dialog with changes asks before it replaces the dialog.
async fn check_other_tool_over_dialog(shell: &Shell, report: &Report) {
  let Some((_, form)) = open(shell, "extrude").await else {
    return;
  };
  form.set_text(extrude::DISTANCE, "4 mm");
  ActionGroupExt::activate_action(&shell.window, "tool-revolve", None);
  sleep(300).await;
  let asked = shell.window.visible_dialog();
  report.borrow_mut().check(
    "features: another tool's accelerator over a dialog with changes asks 'Discard changes?' and keeps the dialog",
    asked.is_some() && shell.tools.active_tool() == Some("extrude"),
  );
  if let Some(dialog) = asked {
    dialog.close();
  }
  sleep(200).await;
  escape(shell).await;
}

async fn check_revolve(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "revolve").await else {
    report.borrow_mut().check("features: the Revolve dialog opens", false);
    return;
  };
  form.set_refs(revolve::PROFILE, vec![profile(shell, "Ring sketch")]);
  form.set_refs(revolve::AXIS, vec![y_axis()]);
  let shown = ready(&form).await && wait_for(|| shell.viewport.body_count() == 1).await;
  report.borrow_mut().check(
    "features: Revolve previews a full turn of the ring about the Y axis (Pappus: 2 pi x 35 x 100 mm3)",
    shown && near(preview_volume(&form), 2.0 * PI * 35.0 * 100.0) && shell.session.document().bodies().is_empty(),
  );
  shots(shell, report, "revolve").await;
  form.set_bool(revolve::FULL, false);
  form.set_text(revolve::ANGLE, "90 deg");
  ready(&form).await;
  report.borrow_mut().check(
    "features: Revolve 90 degrees is a quarter",
    near(preview_volume(&form), PI * 35.0 * 100.0 / 2.0),
  );
  form.set_bool(revolve::FULL, true);
  ready(&form).await;
  let done = commit(shell, &panel, "revolve").await;
  report.borrow_mut().check(
    "features: OK commits one undo step 'Revolve' with the analytic volume",
    done
      && shell.session.undo_label().as_deref() == Some("Revolve")
      && model_volumes(shell)
        .first()
        .is_some_and(|volume| (volume - 2.0 * PI * 35.0 * 100.0).abs() < 1e-2),
  );
  undo(shell).await;
  report.borrow_mut().check(
    "features: undo removes the revolve and its body",
    shell.session.document().bodies().is_empty() && model_volumes(shell).is_empty(),
  );
}

async fn check_revolve_failure(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "revolve").await else {
    return;
  };
  form.set_refs(revolve::PROFILE, vec![profile(shell, "Base sketch")]);
  form.set_refs(revolve::AXIS, vec![y_axis()]);
  let failed = wait_for(|| matches!(form.preview_status(), PreviewStatus::Failed(_))).await;
  sleep(200).await;
  report.borrow_mut().check(
    "features: an axis through the profile shows the kernel's error in the dialog and disables OK",
    failed
      && !panel.ok_enabled()
      && !panel.status_text().is_empty()
      && panel.status_text() != "Updating the preview\u{2026}",
  );
  panel.press_ok();
  let done = wait_for(|| shell.tools.last_end() == Some(("revolve", ToolState::Committed))).await;
  wait_idle(shell).await;
  let document = shell.session.document();
  let kept = document.timeline().last().is_some_and(|step| {
    matches!(step.kind, StepKind::Revolve(_)) && matches!(step.state, daidalos_model::document::StepState::Error(_))
  });
  report.borrow_mut().check(
    "features: committed through the race path the revolve keeps its error and the model stays usable (AC-4.10)",
    done && kept && shell.session.model().is_some_and(|model| !model.is_complete()),
  );
  undo(shell).await;
}

async fn check_sweep(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "sweep").await else {
    report.borrow_mut().check("features: the Sweep dialog opens", false);
    return;
  };
  form.set_refs(sweep::PROFILE, vec![profile(shell, "Circle sketch")]);
  form.set_refs(
    sweep::PATH,
    vec![candidate(&form, sweep::PATH, RefKind::Path, "Path sketch")],
  );
  let shown = ready(&form).await;
  report.borrow_mut().check(
    "features: Sweep of the circle along the vertical line is a cylinder (pi x 25 x 40 mm3)",
    shown && near(preview_volume(&form), PI * 25.0 * 40.0),
  );
  let done = commit(shell, &panel, "sweep").await;
  report.borrow_mut().check(
    "features: OK commits the sweep as one undo step",
    done && shell.session.undo_label().as_deref() == Some("Sweep") && model_volumes(shell).len() == 1,
  );
  undo(shell).await;
}

async fn check_loft(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "loft").await else {
    report.borrow_mut().check("features: the Loft dialog opens", false);
    return;
  };
  report.borrow_mut().check(
    "features: the Loft dialog needs two profiles",
    !panel.ok_enabled() && !form.view().can_confirm,
  );
  form.set_refs(
    loft::PROFILES,
    vec![profile(shell, "Top sketch"), profile(shell, "Base sketch")],
  );
  form.set_choice(loft::MODE, 1);
  let shown = ready(&form).await;
  report.borrow_mut().check(
    "features: a ruled loft of the base and the top is a prismatoid (12000 mm3)",
    shown && near(preview_volume(&form), 12000.0) && panel.ok_enabled(),
  );
  let moved = crate::forms::field::moved(form.values().refs(loft::PROFILES), 0, false);
  form.set_refs(loft::PROFILES, moved);
  ready(&form).await;
  report.borrow_mut().check(
    "features: moving a profile down keeps the list and the volume",
    form.values().refs(loft::PROFILES).len() == 2 && near(preview_volume(&form), 12000.0),
  );
  shots(shell, report, "loft").await;
  let done = commit(shell, &panel, "loft").await;
  report.borrow_mut().check(
    "features: OK commits the loft as one undo step",
    done
      && shell.session.undo_label().as_deref() == Some("Loft")
      && near(model_volumes(shell).first().copied(), 12000.0),
  );
  edit_loft(shell, report).await;
  undo(shell).await;
}

pub(crate) fn last_step(shell: &Shell) -> StepId {
  shell.session.document().timeline().last().expect("a step").id
}

async fn edit_loft(shell: &Shell, report: &Report) {
  let step = last_step(shell);
  ActionGroupExt::activate_action(&shell.window, "edit-step", Some(&step.0.to_variant()));
  wait_for(|| shell.tools.form_panel().is_some()).await;
  let (Some(panel), Some(form)) = (shell.tools.form_panel(), shell.tools.form()) else {
    report
      .borrow_mut()
      .check("features: Edit Feature opens the Loft dialog", false);
    return;
  };
  let loaded = form.heading() == "Edit Loft" && form.values().choice(loft::MODE) == 1;
  form.set_choice(loft::MODE, 0);
  ready(&form).await;
  let done = commit(shell, &panel, "loft").await;
  let smooth = shell
    .session
    .document()
    .timeline()
    .last()
    .is_some_and(|step| matches!(&step.kind, StepKind::Loft(loft) if loft.mode == LoftMode::Smooth));
  report.borrow_mut().check(
    "features: Edit Feature loads the loft, changes the surface and commits 'Edit Loft'",
    loaded && done && smooth && shell.session.undo_label().as_deref() == Some("Edit Loft"),
  );
  undo(shell).await;
}

pub(crate) async fn extrude_new(shell: &Shell, sketch: &str, distance: &str) -> bool {
  let Some((panel, form)) = open(shell, "extrude").await else {
    return false;
  };
  form.set_refs(extrude::PROFILE, vec![profile(shell, sketch)]);
  form.set_text(extrude::DISTANCE, distance);
  ready(&form).await;
  commit(shell, &panel, "extrude").await
}

async fn check_extrude_to_plane(shell: &Shell, report: &Report) {
  let Some((_, form)) = open(shell, "extrude").await else {
    return;
  };
  form.set_refs(extrude::PROFILE, vec![profile(shell, "Base sketch")]);
  form.set_choice(extrude::EXTENT, 3);
  let top = candidate(&form, extrude::TO_PLANE, RefKind::Plane, "Top plane");
  form.set_refs(extrude::TO_PLANE, vec![top]);
  let shown = ready(&form).await;
  report.borrow_mut().check(
    "features: Extrude up to the plane 30 mm above reaches it (40 x 20 x 30 mm3); the origin planes are offered too",
    shown
      && near(preview_volume(&form), 24000.0)
      && form.candidates(extrude::TO_PLANE, RefKind::Plane).len() == 4
      && matches!(
        form.candidates(extrude::TO_PLANE, RefKind::Plane)[0].1,
        RefValue::Plane(PlaneRef::Origin { .. })
      ),
  );
  escape(shell).await;
}

async fn check_combine_and_switch(shell: &Shell, report: &Report) {
  let made = extrude_new(shell, "Base sketch", "10 mm").await && extrude_new(shell, "Circle sketch", "20 mm").await;
  let bodies = shell.session.document().bodies().to_vec();
  report.borrow_mut().check(
    "features: two extrusions make two bodies and Combine is enabled",
    made
      && bodies.len() == 2
      && shell
        .window
        .lookup_action("tool-combine")
        .is_some_and(|action| action.is_enabled()),
  );
  if bodies.len() != 2 {
    return;
  }
  check_combine(shell, report, &bodies).await;
  check_switch_operation(shell, report, &bodies).await;
  undo(shell).await;
  undo(shell).await;
}

async fn check_combine(shell: &Shell, report: &Report, bodies: &[daidalos_model::document::Body]) {
  let Some((panel, form)) = open(shell, "combine").await else {
    report.borrow_mut().check("features: the Combine dialog opens", false);
    return;
  };
  form.set_refs(combine::TARGET, vec![RefValue::Body(bodies[0].id)]);
  form.set_refs(combine::TOOLS, vec![RefValue::Body(bodies[1].id)]);
  form.set_choice(combine::OPERATION, 1);
  let shown = ready(&form).await;
  let cut = 8000.0 - PI * 25.0 * 10.0;
  report.borrow_mut().check(
    "features: Combine cut previews the base minus the circle's cylinder (8000 - 785.4 mm3), tools used up",
    shown && near(preview_volume(&form), cut) && form.preview_model().is_some_and(|model| model.bodies().len() == 1),
  );
  shots(shell, report, "combine").await;
  let done = commit(shell, &panel, "combine").await;
  report.borrow_mut().check(
    "features: OK commits the combine as one undo step and the tool body is gone",
    done && shell.session.undo_label().as_deref() == Some("Combine") && model_volumes(shell).len() == 1,
  );
  undo(shell).await;
  report.borrow_mut().check(
    "features: undo of the combine brings both bodies back",
    model_volumes(shell).len() == 2,
  );
}

async fn check_switch_operation(shell: &Shell, report: &Report, bodies: &[daidalos_model::document::Body]) {
  let document = shell.session.document();
  let second = document
    .timeline()
    .last()
    .map(|step| step.id)
    .expect("the second extrusion");
  ActionGroupExt::activate_action(&shell.window, "edit-step", Some(&second.0.to_variant()));
  wait_for(|| shell.tools.form_panel().is_some()).await;
  let (Some(panel), Some(form)) = (shell.tools.form_panel(), shell.tools.form()) else {
    report
      .borrow_mut()
      .check("features: Edit Feature opens the Extrude dialog", false);
    return;
  };
  form.set_choice(operation::OPERATION, 1);
  form.set_refs(operation::TARGET, vec![RefValue::Body(bodies[0].id)]);
  ready(&form).await;
  let done = commit(shell, &panel, "extrude").await;
  report.borrow_mut().check(
    "features: editing an extrusion from New body to Join removes its body record in one undo step",
    done
      && shell.session.undo_label().as_deref() == Some("Edit Extrude")
      && shell.session.document().bodies().len() == 1
      && near(model_volumes(shell).first().copied(), 8000.0 + PI * 25.0 * 10.0),
  );
  undo(shell).await;
  report.borrow_mut().check(
    "features: one undo brings the second body back",
    shell.session.document().bodies().len() == 2 && model_volumes(shell).len() == 2,
  );
}

pub async fn run(shell: &Shell, report: &Report) {
  crate::session::drive::load_demo(&shell.session, "solids");
  let loaded = wait_for(|| {
    shell.session.document().timeline().len() == 6 && shell.session.model().is_some_and(|model| model.is_complete())
  })
  .await;
  report.borrow_mut().check("features: the solids demo is loaded", loaded);
  if !loaded {
    return;
  }
  sleep(300).await;
  check_registered(shell, report);
  check_revolve(shell, report).await;
  check_revolve_failure(shell, report).await;
  check_sweep_and_loft(shell, report).await;
  check_extrude_to_plane(shell, report).await;
  check_combine_and_switch(shell, report).await;
  restore_demo(shell).await;
}

async fn check_sweep_and_loft(shell: &Shell, report: &Report) {
  check_sweep(shell, report).await;
  check_loft(shell, report).await;
  check_other_tool_over_dialog(shell, report).await;
}

/// The next smoke part starts from the `sketch` demo too.
async fn restore_demo(shell: &Shell) {
  crate::smoke::fresh_demo(shell, "sketch").await;
  sleep(300).await;
}
