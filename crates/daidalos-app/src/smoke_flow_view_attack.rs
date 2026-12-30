//! Tester attacks on the viewport and the work-area scheme (FR-19, FR-22), run at the end of the part `flow`: with
//! "Auto-fit view" off the camera stays put through suppress, hide, rollback, undo and redo; the work-area scheme is
//! switched while a sketch and a feature dialog are open. Every check says what it saw.

use gtk::gio::prelude::ActionGroupExt;

use crate::session::RowKey;
use crate::settings::work_area::WorkAreaScheme;
use crate::smoke::{Report, sleep};
use crate::smoke_flow::{ESCAPE, start_sketch};
use crate::smoke_flow_tools::{KEY_X, open_with_keys};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::smoke_sketch::{action, wait_idle};
use crate::viewport::pose::Pose;
use crate::window::Shell;

fn camera(shell: &Shell) -> Pose {
  shell.viewport.settle_camera();
  shell.viewport.camera().pose()
}

/// Runs `what`, waits for the rebuild and checks the camera.
async fn unchanged(shell: &Shell, report: &Report, start: Pose, label: &str, what: impl FnOnce()) {
  what();
  wait_idle(shell).await;
  sleep(400).await;
  let now = camera(shell);
  report.borrow_mut().check(
    &format!(
      "attack: {label} leaves the camera where it was (auto-fit {}, same {})",
      shell.viewport.auto_fit_on(),
      now == start
    ),
    now == start && !shell.viewport.auto_fit_on(),
  );
}

async fn camera_through_edits(shell: &Shell, report: &Report) {
  let document = shell.session.document();
  let (Some(body), Some(first)) = (
    document.bodies().first().map(|body| body.id),
    document.timeline().first().map(|s| s.id),
  ) else {
    report
      .borrow_mut()
      .check("attack: the document has a body and a step to attack", false);
    return;
  };
  let key = RowKey::Body(body);
  let start = camera(shell);
  let session = &shell.session;
  unchanged(shell, report, start, "hiding a body", || {
    session.set_visible(&key, false)
  })
  .await;
  unchanged(shell, report, start, "showing a body", || {
    session.set_visible(&key, true)
  })
  .await;
  unchanged(shell, report, start, "suppressing the step of a body", || {
    let _ = session.set_suppressed(&key, true);
  })
  .await;
  unchanged(shell, report, start, "restoring it", || {
    let _ = session.set_suppressed(&key, false);
  })
  .await;
  unchanged(shell, report, start, "rolling back to the first step", || {
    let _ = session.set_rollback(Some(first));
  })
  .await;
  unchanged(shell, report, start, "clearing the rollback", || {
    let _ = session.set_rollback(None);
  })
  .await;
  for name in ["undo", "undo", "redo", "redo"] {
    unchanged(shell, report, start, name, || {
      ActionGroupExt::activate_action(&shell.window, name, None);
    })
    .await;
  }
}

async fn quads_stay_away(shell: &Shell, report: &Report) {
  let planes = shell.viewport.options().planes;
  report.borrow_mut().check(
    &format!("attack: no origin plane quads are drawn outside the plane choice (planes {planes})"),
    !planes,
  );
}

/// The scheme is switched while a sketch is open and while a dialog is open: both stay open and the colours follow.
async fn scheme_while_open(shell: &Shell, report: &Report) {
  shell.keeper.set_work_area(WorkAreaScheme::Dark);
  sleep(200).await;
  let started = start_sketch(shell).await;
  let mut seen = Vec::new();
  for scheme in [
    WorkAreaScheme::Light,
    WorkAreaScheme::Dark,
    WorkAreaScheme::Follow,
    WorkAreaScheme::Light,
  ] {
    shell.keeper.set_work_area(scheme);
    sleep(250).await;
    seen.push((
      scheme,
      shell.viewport.colors().dark,
      shell.tools.sketch_frame().is_some(),
    ));
  }
  let ok = seen.iter().all(|(scheme, dark, open)| {
    *open
      && match scheme {
        WorkAreaScheme::Light => !*dark,
        WorkAreaScheme::Dark => *dark,
        WorkAreaScheme::Follow => true,
      }
  });
  report.borrow_mut().check(
    &format!("attack: switching the work-area scheme with a sketch open keeps it open and recolours (started {started}, {seen:?})"),
    started && ok,
  );
  action(shell, "finish");
  wait_for(|| shell.tools.active_tool().is_none()).await;
  wait_idle(shell).await;
}

/// The scheme is switched while the Extrude dialog is open.
async fn scheme_with_dialog(shell: &Shell, input: &RealInput, report: &Report) {
  let dialog = open_with_keys(shell, input, "extrude", KEY_X).await;
  let opened = dialog.is_some();
  shell.keeper.set_work_area(WorkAreaScheme::Dark);
  sleep(250).await;
  let dark = shell.viewport.colors().dark;
  let still = shell.tools.active_tool() == Some("extrude");
  report.borrow_mut().check(
    &format!("attack: switching the work-area scheme with a dialog open keeps it open (opened {opened}, dark {dark}, still open {still})"),
    opened && dark && still,
  );
  input.key(ESCAPE).await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
  shell.keeper.set_work_area(WorkAreaScheme::Follow);
  sleep(200).await;
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  camera_through_edits(shell, report).await;
  quads_stay_away(shell, report).await;
  scheme_while_open(shell, report).await;
  scheme_with_dialog(shell, input, report).await;
}
