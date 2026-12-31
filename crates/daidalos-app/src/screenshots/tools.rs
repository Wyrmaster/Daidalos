//! The states of the feature, modify, transform and construct dialogs that the manual shows (T-58, AC-11.14): each opens
//! on the demo document the smoke run uses for it and takes the values of its smoke check, but is never committed. The
//! image shows the properties panel with the dialog in it.

use super::Scene;
use crate::forms::field::RefValue;
use crate::forms::session::FormSession;
use crate::forms::{combine, construct, draft, dressup, hole, loft, mirror, pattern, revolve, shell as shell_form};
use crate::forms::{sweep, transform};
use crate::smoke::sleep;
use crate::smoke_features::{candidate, escape, extrude_new, open, profile, ready, y_axis};
use crate::smoke_modify::{block_body, side_faces, top_face};
use crate::smoke_panels::wait_for;
use crate::window::Shell;
use daidalos_model::document::{OriginPlane, PlaneRef};
use std::rc::Rc;

fn reached(done: bool, what: &str) -> Result<(), String> {
  done.then_some(()).ok_or_else(|| format!("did not reach: {what}"))
}

/// Loads a demo document of the smoke run and waits until its model is complete.
async fn load(shell: &Shell, name: &str, steps: usize) -> Result<(), String> {
  crate::session::drive::load_demo(&shell.session, name);
  let loaded = wait_for(|| {
    shell.session.document().timeline().len() == steps && shell.session.model().is_some_and(|model| model.is_complete())
  })
  .await;
  sleep(400).await;
  reached(loaded, &format!("the {name} demo"))
}

/// Opens the dialog of the tool `id` and returns its form.
async fn dialog(shell: &Shell, id: &str) -> Result<Rc<FormSession>, String> {
  open(shell, id)
    .await
    .map(|(_, form)| form)
    .ok_or_else(|| format!("the {id} dialog did not open"))
}

/// Waits for the preview of the form, so the dialog is shown with its values and the result in the 3D view.
async fn previewed(form: &FormSession, what: &str) -> Result<(), String> {
  reached(ready(form).await, what)?;
  sleep(300).await;
  Ok(())
}

async fn revolve(shell: &Shell) -> Result<(), String> {
  load(shell, "solids", 6).await?;
  let form = dialog(shell, "revolve").await?;
  form.set_refs(revolve::PROFILE, vec![profile(shell, "Ring sketch")]);
  form.set_refs(revolve::AXIS, vec![y_axis()]);
  previewed(&form, "the revolve preview").await
}

async fn sweep(shell: &Shell) -> Result<(), String> {
  load(shell, "solids", 6).await?;
  let form = dialog(shell, "sweep").await?;
  form.set_refs(sweep::PROFILE, vec![profile(shell, "Circle sketch")]);
  let path = candidate(&form, sweep::PATH, crate::forms::field::RefKind::Path, "Path sketch");
  form.set_refs(sweep::PATH, vec![path]);
  previewed(&form, "the sweep preview").await
}

async fn loft(shell: &Shell) -> Result<(), String> {
  load(shell, "solids", 6).await?;
  let form = dialog(shell, "loft").await?;
  let profiles = vec![profile(shell, "Top sketch"), profile(shell, "Base sketch")];
  form.set_refs(loft::PROFILES, profiles);
  form.set_choice(loft::MODE, 1);
  previewed(&form, "the loft preview").await
}

async fn combine(shell: &Shell) -> Result<(), String> {
  load(shell, "solids", 6).await?;
  let made = extrude_new(shell, "Base sketch", "10 mm").await && extrude_new(shell, "Circle sketch", "20 mm").await;
  let bodies = shell.session.document().bodies().to_vec();
  reached(made && bodies.len() == 2, "two bodies to combine")?;
  let form = dialog(shell, "combine").await?;
  form.set_refs(combine::TARGET, vec![RefValue::Body(bodies[0].id)]);
  form.set_refs(combine::TOOLS, vec![RefValue::Body(bodies[1].id)]);
  form.set_choice(combine::OPERATION, 1);
  previewed(&form, "the combine preview").await
}

async fn chamfer(shell: &Shell) -> Result<(), String> {
  load(shell, "parts", 2).await?;
  let (panel, form) = open(shell, "chamfer").await.ok_or("the chamfer dialog did not open")?;
  panel.set_select(dressup::EDGES, true);
  sleep(300).await;
  let item = crate::smoke_modify::top_item(shell).ok_or("the block has no top face")?;
  shell.viewport.selection().set([item]);
  reached(
    wait_for(|| form.values().refs(dressup::EDGES).len() == 4).await,
    "the edges of the top face",
  )?;
  panel.set_select(dressup::EDGES, false);
  form.set_text(dressup::SIZE, "1 mm");
  previewed(&form, "the chamfer preview").await
}

async fn shell_dialog(shell: &Shell) -> Result<(), String> {
  load(shell, "parts", 2).await?;
  let form = dialog(shell, "shell").await?;
  form.set_refs(shell_form::FACES, top_face(shell).into_iter().collect());
  form.set_text(shell_form::THICKNESS, "2 mm");
  previewed(&form, "the shell preview").await
}

async fn hole(shell: &Shell) -> Result<(), String> {
  load(shell, "parts", 2).await?;
  let form = dialog(shell, "hole").await?;
  let face = top_face(shell).ok_or("the block has no top face")?;
  form.set_refs(hole::FACE, vec![face]);
  form.set_text(hole::DIAMETER, "6 mm");
  form.set_choice(hole::TYPE, 1);
  form.set_text(hole::HEAD_DIAMETER, "12 mm");
  form.set_text(hole::HEAD_DEPTH, "4 mm");
  form.set_text(hole::DEPTH, "10 mm");
  previewed(&form, "the hole preview").await
}

async fn draft_dialog(shell: &Shell) -> Result<(), String> {
  load(shell, "parts", 2).await?;
  let form = dialog(shell, "draft").await?;
  form.set_refs(draft::FACES, side_faces(shell));
  let plane = RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Xy });
  form.set_refs(draft::PLANE, vec![plane]);
  form.set_text(draft::ANGLE, "5 deg");
  previewed(&form, "the draft preview").await
}

/// A dialog on the block of the parts demo that takes bodies.
async fn on_block(shell: &Shell, id: &str) -> Result<(Rc<FormSession>, RefValue), String> {
  load(shell, "parts", 2).await?;
  let form = dialog(shell, id).await?;
  let body = block_body(shell).ok_or("the demo has no body")?;
  Ok((form, RefValue::Body(body)))
}

async fn mirror(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_block(shell, "mirror").await?;
  form.set_refs(mirror::BODIES, vec![body]);
  let plane = RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Yz });
  form.set_refs(mirror::PLANE, vec![plane]);
  previewed(&form, "the mirror preview").await
}

async fn pattern(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_block(shell, "pattern").await?;
  form.set_refs(pattern::BODIES, vec![body]);
  form.set_refs(pattern::DIRECTION_A, vec![x_axis()]);
  form.set_text(pattern::COUNT_A, "3");
  form.set_text(pattern::SPACING_A, "50 mm");
  previewed(&form, "the pattern preview").await
}

fn x_axis() -> RefValue {
  use daidalos_model::document::{AxisRef, OriginAxis};
  RefValue::Axis(AxisRef::Origin { axis: OriginAxis::X })
}

async fn move_dialog(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_block(shell, "move").await?;
  form.set_refs(transform::BODIES, vec![body]);
  form.set_text(transform::X, "60 mm");
  form.set_bool(transform::COPY, true);
  previewed(&form, "the move preview").await
}

async fn scale(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_bracket_block(shell, "scale").await?;
  form.set_refs(transform::BODIES, vec![body]);
  form.set_text(transform::FACTOR, "1.5");
  fitted(shell);
  previewed(&form, "the scale preview").await
}

/// A dialog on the small block of the bracket demo (a plate and a block next to it): the handles of a body that is not
/// bigger than the picture stand where they can be seen.
async fn on_bracket_block(shell: &Shell, id: &str) -> Result<(Rc<FormSession>, RefValue), String> {
  load(shell, "bracket", 8).await?;
  let form = dialog(shell, id).await?;
  let body = shell
    .session
    .document()
    .bodies()
    .last()
    .map(|body| body.id)
    .ok_or("the demo has no body")?;
  Ok((form, RefValue::Body(body)))
}

/// Fits the isometric view to the model so that the handles (which stand away from the body) are in the picture.
fn fitted(shell: &Shell) {
  shell
    .viewport
    .show_view_fitted(crate::viewport::pose::StandardView::Isometric, false);
}

async fn scale_axes(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_bracket_block(shell, "scale").await?;
  form.set_refs(transform::BODIES, vec![body]);
  form.set_bool(transform::UNIFORM, false);
  form.set_text(transform::FACTOR_X, "1.5");
  form.set_text(transform::FACTOR_Y, "1");
  form.set_text(transform::FACTOR_Z, "2");
  fitted(shell);
  previewed(&form, "the per-axis scale preview").await
}

/// Move with plain numbers: the three arrows stand at the block and can be dragged.
async fn handles_move(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_bracket_block(shell, "move").await?;
  form.set_refs(transform::BODIES, vec![body]);
  fitted(shell);
  previewed(&form, "the move preview with its arrows").await
}

/// Rotate: the ring about the chosen axis.
async fn handles_rotate(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_bracket_block(shell, "move").await?;
  form.set_refs(transform::BODIES, vec![body]);
  form.set_bool(transform::ROTATE, true);
  form.set_refs(
    transform::AXIS,
    vec![RefValue::Axis(daidalos_model::document::AxisRef::Origin {
      axis: daidalos_model::document::OriginAxis::Z,
    })],
  );
  form.set_text(transform::ANGLE, "30 deg");
  fitted(shell);
  previewed(&form, "the rotate preview with its ring").await
}

/// Move with a formula in X: that arrow is locked (grey), the other two are free.
async fn handles_locked(shell: &Shell) -> Result<(), String> {
  let (form, body) = on_bracket_block(shell, "move").await?;
  form.set_refs(transform::BODIES, vec![body]);
  form.set_text(transform::X, "5 mm + 5 mm");
  fitted(shell);
  previewed(&form, "the move preview with a locked arrow").await
}

/// Mirror with its plane field asking: the three origin planes are drawn and can be clicked.
async fn pick_plane(shell: &Shell) -> Result<(), String> {
  load(shell, "parts", 2).await?;
  let (panel, form) = open(shell, "mirror").await.ok_or("the mirror dialog did not open")?;
  let body = block_body(shell).ok_or("the demo has no body")?;
  form.set_refs(mirror::BODIES, vec![RefValue::Body(body)]);
  panel.set_select(mirror::PLANE, true);
  // There is no plane yet, so there is no preview to wait for: the planes are drawn while the field asks.
  sleep(1200).await;
  Ok(())
}

async fn plane(shell: &Shell) -> Result<(), String> {
  load(shell, "parts", 2).await?;
  let form = dialog(shell, "plane").await?;
  let base = RefValue::Plane(PlaneRef::Origin { plane: OriginPlane::Yz });
  form.set_refs(construct::BASE, vec![base]);
  form.set_text(construct::DISTANCE, "40 mm");
  previewed(&form, "the construction plane preview").await
}

async fn axis(shell: &Shell) -> Result<(), String> {
  load(shell, "parts", 2).await?;
  let form = dialog(shell, "axis").await?;
  form.set_refs(construct::POINT_1, vec![RefValue::Point([0.0; 3])]);
  form.set_refs(construct::POINT_2, vec![RefValue::Point([0.0, 0.0, 20.0])]);
  previewed(&form, "the construction axis preview").await
}

/// Reaches the state of one of the tool dialogs.
pub async fn enter(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::Revolve | Scene::Sweep | Scene::Loft | Scene::Combine => features(shell, scene).await,
    Scene::Chamfer | Scene::Shell | Scene::Hole | Scene::Draft => modify(shell, scene).await,
    Scene::Mirror
    | Scene::Pattern
    | Scene::Move
    | Scene::Scale
    | Scene::ScaleAxes
    | Scene::HandlesMove
    | Scene::HandlesRotate
    | Scene::HandlesLocked
    | Scene::PickPlane => transform(shell, scene).await,
    _ => construct(shell, scene).await,
  }
}

async fn features(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::Revolve => revolve(shell).await,
    Scene::Sweep => sweep(shell).await,
    Scene::Loft => loft(shell).await,
    _ => combine(shell).await,
  }
}

async fn modify(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::Chamfer => chamfer(shell).await,
    Scene::Shell => shell_dialog(shell).await,
    Scene::Hole => hole(shell).await,
    _ => draft_dialog(shell).await,
  }
}

async fn transform(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::Mirror => mirror(shell).await,
    Scene::Pattern => pattern(shell).await,
    Scene::Move => move_dialog(shell).await,
    Scene::Scale => scale(shell).await,
    other => handle_scene(shell, other).await,
  }
}

/// The scenes of Scale per axis, the handles and the origin plane pick.
async fn handle_scene(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::ScaleAxes => scale_axes(shell).await,
    Scene::HandlesMove => handles_move(shell).await,
    Scene::HandlesRotate => handles_rotate(shell).await,
    Scene::HandlesLocked => handles_locked(shell).await,
    _ => pick_plane(shell).await,
  }
}

async fn construct(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::Plane => plane(shell).await,
    _ => axis(shell).await,
  }
}

/// Closes the dialog without a change.
pub async fn leave(shell: &Shell) {
  escape(shell).await;
}

/// The scenes handled by [`enter`].
pub const fn handles(scene: Scene) -> bool {
  matches!(
    scene,
    Scene::Revolve
      | Scene::Sweep
      | Scene::Loft
      | Scene::Combine
      | Scene::Chamfer
      | Scene::Shell
      | Scene::Hole
      | Scene::Draft
      | Scene::Mirror
      | Scene::Pattern
      | Scene::Move
      | Scene::Scale
      | Scene::ScaleAxes
      | Scene::HandlesMove
      | Scene::HandlesRotate
      | Scene::HandlesLocked
      | Scene::PickPlane
      | Scene::Plane
      | Scene::Axis
  )
}
