//! The modify part of the smoke run (T-39): the dialogs of Modify (fillet, chamfer, shell, hole, draft), Transform (mirror,
//! pattern, move, scale) and Construct (plane, axis) on the `parts` demo (a 40 x 20 x 10 mm block), through the window's own
//! actions: each opens, takes its values (a fillet through the real select mode with a picked face), shows a preview with
//! the analytic volume, commits one undo step with OK and goes with undo; the failure paths; Edit Feature; screenshots of
//! the fillet (with its edge chips), the hole (with the counterbore fields) and the pattern in light and dark.

use std::f64::consts::PI;

use daidalos_model::document::{BodyId, OriginAxis, OriginPlane, PlaneRef, StepState};
use gtk::gio::prelude::ActionGroupExt;
use gtk::prelude::*;

use crate::forms::field::{RefKind, RefValue};
use crate::forms::preview::PreviewStatus;
use crate::forms::{construct, draft, dressup, hole, mirror, pattern, shell as shell_form, transform};
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::smoke_features::{commit, escape, last_step, model_volumes, near, open, preview_volume, ready, undo};
use crate::smoke_panels::{icon_found, wait_for};
use crate::smoke_tools::wait_idle;
use crate::tools::builtin;
use crate::tools::tool::ToolState;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;

const BLOCK: f64 = 8000.0;

async fn shots(shell: &Shell, report: &Report, what: &str) {
  crate::toasts::dismiss_all();
  sleep(300).await;
  for (scheme, name) in [
    (adw::ColorScheme::ForceDark, "dark"),
    (adw::ColorScheme::ForceLight, "light"),
  ] {
    adw::StyleManager::default().set_color_scheme(scheme);
    sleep(500).await;
    screenshot_retry(shell, report, &format!("modify-{what}-{name}")).await;
  }
  adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

pub(crate) fn block_body(shell: &Shell) -> Option<BodyId> {
  shell.session.document().bodies().first().map(|body| body.id)
}

/// The index of the first face whose normal satisfies `wanted`.
fn face_index(shell: &Shell, body: BodyId, wanted: fn([f32; 3]) -> bool) -> Option<u32> {
  let geometry = shell.viewport.geometry(body)?;
  geometry
    .face_marks
    .iter()
    .position(|mark| mark.normal.is_some_and(wanted))
    .map(|index| index as u32)
}

fn is_top(normal: [f32; 3]) -> bool {
  normal[2] > 0.99
}

pub(crate) fn top_item(shell: &Shell) -> Option<SelectionItem> {
  let body = block_body(shell)?;
  Some(SelectionItem::Face {
    body,
    index: face_index(shell, body, is_top)?,
  })
}

pub(crate) fn top_face(shell: &Shell) -> Option<RefValue> {
  match shell.viewport.reference_for(&top_item(shell)?) {
    Ok(crate::viewport::widget::ItemReference::Face(face)) => Some(RefValue::Face(face)),
    _ => None,
  }
}

pub(crate) fn side_faces(shell: &Shell) -> Vec<RefValue> {
  let Some(body) = block_body(shell) else {
    return Vec::new();
  };
  let Some(geometry) = shell.viewport.geometry(body) else {
    return Vec::new();
  };
  (0..geometry.face_marks.len())
    .filter(|&index| {
      geometry.face_marks[index]
        .normal
        .is_some_and(|normal| normal[2].abs() < 1e-3)
    })
    .filter_map(|index| {
      let item = SelectionItem::Face {
        body,
        index: index as u32,
      };
      match shell.viewport.reference_for(&item) {
        Ok(crate::viewport::widget::ItemReference::Face(face)) => Some(RefValue::Face(face)),
        _ => None,
      }
    })
    .collect()
}

fn undo_label(shell: &Shell) -> Option<String> {
  shell.session.undo_label()
}

async fn check_registered(shell: &Shell, report: &Report) {
  let ids = [
    builtin::FILLET,
    builtin::CHAMFER,
    builtin::SHELL,
    builtin::HOLE,
    builtin::DRAFT,
    builtin::MIRROR,
    builtin::PATTERN,
    builtin::MOVE,
    builtin::SCALE,
    builtin::PLANE,
    builtin::AXIS,
  ];
  let enabled = |id: &str| {
    shell
      .window
      .lookup_action(&format!("tool-{id}"))
      .is_some_and(|action| action.is_enabled())
  };
  let icons = ids.iter().all(|id| icon_found(&format!("daidalos-{id}-symbolic")));
  report.borrow_mut().check(
    "modify: the 11 dialogs are in the Create/Edit menu with icons and are enabled for a document with a body",
    icons && ids.iter().all(|id| enabled(id)),
  );
  let app = shell.window.application();
  let accelerated = ids.iter().all(|id| {
    app
      .as_ref()
      .is_some_and(|app| !app.accels_for_action(&format!("win.tool-{id}")).is_empty())
  });
  report
    .borrow_mut()
    .check("modify: every dialog has an accelerator with modifiers", accelerated);
}

/// The fillet dialog: the select mode takes a picked face as its four edges.
async fn check_fillet(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "fillet").await else {
    report.borrow_mut().check("modify: the Fillet dialog opens", false);
    return;
  };
  let item = top_item(shell);
  panel.set_select(dressup::EDGES, true);
  sleep(300).await;
  if let Some(item) = item {
    shell.viewport.selection().set([item]);
  }
  let chips = wait_for(|| form.values().refs(dressup::EDGES).len() == 4).await;
  let lit = match form.values().refs(dressup::EDGES).first() {
    Some(RefValue::Edge(edge)) => shell.viewport.item_of_edge(edge).is_some(),
    _ => false,
  };
  report.borrow_mut().check(
    "modify: select mode takes the four edges of a picked face as chips that can be lit in the viewport",
    chips && lit && shell.viewport.additive_clicks(),
  );
  panel.set_select(dressup::EDGES, false);
  report.borrow_mut().check(
    "modify: leaving select mode keeps clicks collecting while the dialog still takes several edges (T-76)",
    shell.viewport.additive_clicks(),
  );
  form.set_text(dressup::SIZE, "1 mm");
  let shown = ready(&form).await;
  let naive = BLOCK - (1.0 - PI / 4.0) * 120.0;
  report.borrow_mut().check(
    "modify: Fillet previews the rounded top rim (8000 - (1 - pi/4) r2 x 120 mm3, corners within 1 mm3)",
    shown && preview_volume(&form).is_some_and(|volume| (volume - naive).abs() < 1.0),
  );
  shots(shell, report, "fillet").await;
  commit_fillet(shell, report, &panel).await;
  undo(shell).await;
  report.borrow_mut().check(
    "modify: undo takes the fillet away",
    model_volumes(shell)
      .first()
      .is_some_and(|volume| (volume - BLOCK).abs() < 1e-3),
  );
}

async fn commit_fillet(shell: &Shell, report: &Report, panel: &crate::forms::widgets::FormPanel) {
  let done = commit(shell, panel, "fillet").await;
  report.borrow_mut().check(
    "modify: OK commits one undo step 'Fillet'",
    done && undo_label(shell).as_deref() == Some("Fillet") && model_volumes(shell).len() == 1,
  );
  edit_fillet(shell, report).await;
}

async fn edit_fillet(shell: &Shell, report: &Report) {
  let step = last_step(shell);
  ActionGroupExt::activate_action(&shell.window, "edit-step", Some(&step.0.to_variant()));
  wait_for(|| shell.tools.form_panel().is_some()).await;
  let (Some(panel), Some(form)) = (shell.tools.form_panel(), shell.tools.form()) else {
    report
      .borrow_mut()
      .check("modify: Edit Feature opens the Fillet dialog", false);
    return;
  };
  let loaded = form.heading() == "Edit Fillet" && form.values().text(dressup::SIZE) == "1 mm";
  form.set_text(dressup::SIZE, "2 mm");
  ready(&form).await;
  let done = commit(shell, &panel, "fillet").await;
  report.borrow_mut().check(
    "modify: Edit Feature loads the fillet, changes the radius and commits 'Edit Fillet'",
    loaded && done && undo_label(shell).as_deref() == Some("Edit Fillet"),
  );
  undo(shell).await;
}

/// The references to the four top edges of the block, as the viewport gives them.
pub(crate) fn top_edges(shell: &Shell) -> Vec<RefValue> {
  let Some(top) = top_item(shell) else {
    return Vec::new();
  };
  let edges = shell.viewport.edges_of_face(&top).unwrap_or_default();
  edges
    .iter()
    .filter_map(|item| match shell.viewport.reference_for(item) {
      Ok(crate::viewport::widget::ItemReference::Edge(edge)) => Some(RefValue::Edge(edge)),
      _ => None,
    })
    .collect()
}

/// A radius larger than the block: the kernel's message in the dialog, and the race path keeps the error on the step.
async fn check_fillet_failure(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "fillet").await else {
    return;
  };
  form.set_refs(dressup::EDGES, top_edges(shell));
  form.set_text(dressup::SIZE, "50 mm");
  let failed = wait_for(|| matches!(form.preview_status(), PreviewStatus::Failed(_))).await;
  sleep(200).await;
  report.borrow_mut().check(
    "modify: a fillet radius that is too large shows the kernel's error in the dialog and disables OK",
    failed && !panel.ok_enabled() && !panel.status_text().is_empty(),
  );
  panel.press_ok();
  let done = wait_for(|| shell.tools.last_end() == Some(("fillet", ToolState::Committed))).await;
  wait_idle(shell).await;
  report.borrow_mut().check(
    "modify: committed through the race path the fillet keeps its error and the block stays usable (AC-4.10)",
    done
      && step_failed(shell)
      && shell
        .session
        .model()
        .is_some_and(|model| !model.is_complete() && model.bodies().len() == 1),
  );
  undo(shell).await;
}

fn step_failed(shell: &Shell) -> bool {
  let document = shell.session.document();
  document
    .timeline()
    .last()
    .is_some_and(|step| matches!(step.state, StepState::Error(_)))
}

async fn check_hole(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "hole").await else {
    report.borrow_mut().check("modify: the Hole dialog opens", false);
    return;
  };
  let (Some(face), Some(body)) = (top_face(shell), block_body(shell)) else {
    report
      .borrow_mut()
      .check("modify: the top face can be referenced", false);
    return;
  };
  form.set_refs(hole::FACE, vec![face]);
  form.set_text(hole::DIAMETER, "6 mm");
  form.set_choice(hole::TYPE, 1);
  form.set_text(hole::HEAD_DIAMETER, "12 mm");
  form.set_text(hole::HEAD_DEPTH, "4 mm");
  form.set_text(hole::DEPTH, "10 mm");
  let shown = ready(&form).await;
  // Head: 12 mm wide and 4 deep; the shaft goes on to 10 mm.
  let removed = PI * 36.0 * 4.0 + PI * 9.0 * 6.0;
  report.borrow_mut().check(
    "modify: a counterbore hole previews its analytic volume and shows the head fields",
    shown
      && near(preview_volume(&form), BLOCK - removed)
      && form
        .view()
        .fields
        .iter()
        .any(|field| field.id == hole::HEAD_DEPTH && field.visible),
  );
  shots(shell, report, "hole").await;
  let done = commit(shell, &panel, "hole").await;
  report.borrow_mut().check(
    "modify: OK commits one undo step 'Hole'",
    done && undo_label(shell).as_deref() == Some("Hole") && model_volumes(shell).len() == 1 && body.0 > 0,
  );
  undo(shell).await;
}

async fn check_shell_and_draft(shell: &Shell, report: &Report) {
  if let Some((_, form)) = open(shell, "shell").await {
    form.set_refs(shell_form::FACES, top_face(shell).into_iter().collect());
    form.set_text(shell_form::THICKNESS, "2 mm");
    let shown = ready(&form).await;
    report.borrow_mut().check(
      "modify: Shell with the top open previews the walls (8000 - 36 x 16 x 8 mm3)",
      shown && near(preview_volume(&form), BLOCK - 36.0 * 16.0 * 8.0),
    );
    escape(shell).await;
  }
  // After the shell dialog's preview went, the real model has to be on screen again before faces can be referenced.
  wait_for(|| side_faces(shell).len() == 4).await;
  if let Some((_, form)) = open(shell, "draft").await {
    form.set_refs(draft::FACES, side_faces(shell));
    form.set_refs(
      draft::PLANE,
      vec![RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xy })],
    );
    form.set_text(draft::ANGLE, "5 deg");
    let shown = ready(&form).await;
    let t = 5.0_f64.to_radians().tan();
    let expected = 8000.0 - 120.0 * t * 50.0 + 4.0 / 3.0 * t * t * 1000.0;
    report.borrow_mut().check(
      "modify: Draft of the four sides previews the tapered block",
      shown && near(preview_volume(&form), expected),
    );
    escape(shell).await;
  }
}

async fn check_pattern(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "pattern").await else {
    report.borrow_mut().check("modify: the Pattern dialog opens", false);
    return;
  };
  let Some(body) = block_body(shell) else {
    return;
  };
  form.set_refs(pattern::BODIES, vec![RefValue::Body(body)]);
  form.set_refs(
    pattern::DIRECTION_A,
    vec![RefValue::Axis(daidalos_model::document::AxisRef::Origin {
      axis: OriginAxis::X,
    })],
  );
  form.set_text(pattern::COUNT_A, "2");
  form.set_text(pattern::SPACING_A, "50 mm");
  let shown = ready(&form).await;
  report.borrow_mut().check(
    "modify: a rectangular pattern of two blocks previews twice the volume and draws its direction",
    shown && near(preview_volume(&form), 2.0 * BLOCK) && !form.overlay().is_empty(),
  );
  shots(shell, report, "pattern").await;
  let done = commit(shell, &panel, "pattern").await;
  report.borrow_mut().check(
    "modify: OK commits one undo step 'Pattern'",
    done && undo_label(shell).as_deref() == Some("Pattern") && near(model_volumes(shell).first().copied(), 2.0 * BLOCK),
  );
  undo(shell).await;
}

/// A construction plane 40 mm from the YZ plane, then a mirror about it.
async fn check_plane_and_mirror(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "plane").await else {
    report
      .borrow_mut()
      .check("modify: the Construction Plane dialog opens", false);
    return;
  };
  let yz = RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Yz });
  form.set_refs(construct::BASE, vec![yz]);
  form.set_text(construct::DISTANCE, "40 mm");
  ready(&form).await;
  let done = commit(shell, &panel, "plane").await;
  let step = last_step(shell);
  let drawn = shell.session.model().is_some_and(|model| {
    let view = shell.session.snapshot().view;
    crate::sketching::layer::construction_layer(&shell.session.document(), &model, &view).len() == 3
  });
  report.borrow_mut().check(
    "modify: OK commits 'Plane'; the plane is a sketch plane candidate and is drawn in the viewport layer",
    done && undo_label(shell).as_deref() == Some("Plane") && drawn,
  );
  let Some((panel, form)) = open(shell, "mirror").await else {
    return;
  };
  let (Some(body), plane) = (block_body(shell), RefValue::Plane(PlaneRef::Construction { step })) else {
    return;
  };
  form.set_refs(mirror::BODIES, vec![RefValue::Body(body)]);
  form.set_refs(mirror::PLANE, vec![plane]);
  let shown = ready(&form).await;
  report.borrow_mut().check(
    "modify: Mirror about the construction plane previews twice the volume",
    shown && near(preview_volume(&form), 2.0 * BLOCK) && !form.overlay().is_empty(),
  );
  let done = commit(shell, &panel, "mirror").await;
  report.borrow_mut().check(
    "modify: OK commits one undo step 'Mirror'",
    done && undo_label(shell).as_deref() == Some("Mirror") && near(model_volumes(shell).first().copied(), 2.0 * BLOCK),
  );
  undo(shell).await;
  undo(shell).await;
  report.borrow_mut().check(
    "modify: two undos remove the mirror and the plane",
    shell.session.document().timeline().len() == 2,
  );
}

async fn check_move_and_scale(shell: &Shell, report: &Report) {
  let Some(body) = block_body(shell) else {
    return;
  };
  if let Some((panel, form)) = open(shell, "move").await {
    form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
    form.set_text(transform::X, "60 mm");
    form.set_bool(transform::COPY, true);
    let shown = ready(&form).await;
    report.borrow_mut().check(
      "modify: Move with Copy previews two bodies",
      shown && form.preview_model().is_some_and(|model| model.bodies().len() == 2),
    );
    let done = commit(shell, &panel, "move").await;
    report.borrow_mut().check(
      "modify: OK commits one undo step 'Move' and a body record for the copy",
      done && undo_label(shell).as_deref() == Some("Move") && shell.session.document().bodies().len() == 2,
    );
    undo(shell).await;
  }
  if let Some((_, form)) = open(shell, "scale").await {
    form.set_refs(transform::BODIES, vec![RefValue::Body(body)]);
    form.set_text(transform::FACTOR, "2");
    let shown = ready(&form).await;
    report.borrow_mut().check(
      "modify: Scale by 2 previews eight times the volume",
      shown && near(preview_volume(&form), 8.0 * BLOCK),
    );
    escape(shell).await;
  }
}

async fn check_axis(shell: &Shell, report: &Report) {
  let Some((panel, form)) = open(shell, "axis").await else {
    report
      .borrow_mut()
      .check("modify: the Construction Axis dialog opens", false);
    return;
  };
  form.set_refs(construct::POINT_1, vec![RefValue::Point([0.0; 3])]);
  form.set_refs(construct::POINT_2, vec![RefValue::Point([0.0, 0.0, 20.0])]);
  let shown = ready(&form).await;
  report.borrow_mut().check(
    "modify: an axis through two points previews and draws itself",
    shown && !form.overlay().is_empty(),
  );
  let done = commit(shell, &panel, "axis").await;
  let found = shell
    .session
    .model()
    .is_some_and(|model| model.axis_of(last_step(shell)).is_some());
  report.borrow_mut().check(
    "modify: OK commits 'Axis'; the axis is in the model and offered to the dialogs",
    done && found && undo_label(shell).as_deref() == Some("Axis"),
  );
  let offered = open(shell, "pattern").await.is_some_and(|(_, form)| {
    form
      .candidates(pattern::DIRECTION_A, RefKind::Axis)
      .iter()
      .any(|(label, _)| label == "Axis")
  });
  report.borrow_mut().check(
    "modify: the construction axis is a direction of the Pattern dialog",
    offered,
  );
  escape(shell).await;
  undo(shell).await;
}

async fn check_modify_dialogs(shell: &Shell, report: &Report) {
  check_fillet(shell, report).await;
  check_fillet_failure(shell, report).await;
  check_hole(shell, report).await;
  check_shell_and_draft(shell, report).await;
}

async fn check_transform_dialogs(shell: &Shell, report: &Report) {
  check_pattern(shell, report).await;
  check_plane_and_mirror(shell, report).await;
  check_move_and_scale(shell, report).await;
  check_axis(shell, report).await;
}

pub async fn run(shell: &Shell, report: &Report) {
  crate::session::drive::load_demo(&shell.session, "parts");
  let loaded = wait_for(|| {
    shell.session.document().timeline().len() == 2
      && shell.session.model().is_some_and(|model| model.is_complete())
      && shell.viewport.body_count() == 1
  })
  .await;
  report.borrow_mut().check("modify: the parts demo is loaded", loaded);
  if !loaded {
    return;
  }
  sleep(400).await;
  check_registered(shell, report).await;
  check_modify_dialogs(shell, report).await;
  check_transform_dialogs(shell, report).await;
  crate::smoke::fresh_demo(shell, "sketch").await;
  sleep(300).await;
}
