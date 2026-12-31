//! The states of the application that the manual shows (T-58), reached through the same drivers as the smoke run
//! (`smoke_*.rs`) and through the window's own actions.

use super::Scene;
use crate::forms::dressup;
use crate::forms::extrude;
use crate::forms::field::RefValue;
use crate::forms::profiles::profiles_of;
use crate::parameters::dialog::ParametersDialog;
use crate::session::{Group, RowKey};
use crate::settings_window::SettingsDialog;
use crate::smoke::{Report, SmokeReport, fresh_demo, sleep};
use crate::smoke_features::{open, ready};
use crate::smoke_panels::{bodies, measure_faces, show_measure, wait_for};
use crate::smoke_tools::press_escape;
use crate::transfer::export_dialog::ExportDialog;
use crate::transfer::export_draft::{ExportDraft, ExportRequest};
use crate::transfer::import_dialog::ImportDialog;
use crate::transfer::{read_import, write};
use crate::viewport::pose::StandardView;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;
use adw::prelude::*;
use daidalos_io::export::ExportFormat;
use daidalos_model::document::Document;
use daidalos_model::expr::Unit;
use gtk::gio::prelude::ActionGroupExt;

/// A report for the smoke drivers: the scene fails when one of their checks does.
fn checked(report: &Report) -> Result<(), String> {
  let failed: Vec<String> = failed_checks(&report.borrow());
  if failed.is_empty() {
    Ok(())
  } else {
    Err(format!("a step of the driver failed: {}", failed.join("; ")))
  }
}

fn failed_checks(report: &SmokeReport) -> Vec<String> {
  report
    .render()
    .lines()
    .filter_map(|line| line.strip_prefix("FAIL ").map(str::to_string))
    .collect()
}

fn reached(done: bool, what: &str) -> Result<(), String> {
  done.then_some(()).ok_or_else(|| format!("did not reach: {what}"))
}

/// Loads the bracket demo (a plate and a block, with parameters) and waits until the viewport shows both bodies.
async fn load_bracket(shell: &Shell) -> bool {
  let before = shell.session.document();
  crate::session::drive::load_demo(&shell.session, "bracket");
  let changed = wait_for(|| !std::sync::Arc::ptr_eq(&before, &shell.session.document())).await;
  let shown = changed
    && wait_for(|| {
      shell.session.model().is_some_and(|model| model.is_complete())
        && !shell.session.is_rebuilding()
        && shell.viewport.body_count() == 2
        && shell.viewport.is_complete()
    })
    .await;
  shell.viewport.show_view_fitted(StandardView::Isometric, false);
  shown
}

async fn empty_document(shell: &Shell) -> Result<(), String> {
  ActionGroupExt::activate_action(&shell.window, "new", None);
  let empty = wait_for(|| *shell.session.document() == Document::new()).await;
  reached(empty, "an empty document")
}

async fn sketch_constraints(shell: &Shell) -> Result<(), String> {
  let report = Report::default();
  let step = crate::smoke_constraints::start(shell, &report).await;
  let step = step.ok_or("the sketch did not start")?;
  crate::smoke_constraints::draw_and_constrain(shell, &report, step).await;
  crate::smoke_constraints::more_constraints(shell, &report).await;
  // The sketch is small in the plane; come closer so that the glyphs and the dimensions can be read.
  shell.viewport.zoom_by(0.4);
  shell.viewport.settle_camera();
  sleep(300).await;
  checked(&report)
}

/// A rectangle being drawn: the width typed as 40 and the height box waiting with its cursor.
async fn size_boxes(shell: &Shell) -> Result<(), String> {
  use crate::smoke_sketch::{action, pointer};
  use crate::tools::event::{Modifiers, PointerPhase, ToolEvent, ToolKey};
  let report = Report::default();
  crate::smoke_constraints::start(shell, &report)
    .await
    .ok_or("the sketch did not start")?;
  action(shell, "rectangle");
  crate::smoke_sketch::click(shell, (-20.0, -10.0));
  pointer(shell, PointerPhase::Move, 0, (14.0, 12.0));
  for key in [ToolKey::Char('4'), ToolKey::Char('0'), ToolKey::Tab] {
    shell.tools.dispatch(&ToolEvent::Key {
      key,
      modifiers: Modifiers::default(),
    });
  }
  crate::smoke_sketch::dismiss_toasts();
  sleep(300).await;
  checked(&report)
}

async fn extrude_dialog(shell: &Shell) -> Result<(), String> {
  reached(fresh_demo(shell, "sketch").await, "the sketch demo")?;
  let (_, form) = open(shell, "extrude").await.ok_or("the Extrude dialog did not open")?;
  let profile = profiles_of(&shell.session.document())
    .into_iter()
    .next()
    .ok_or("the demo has no profile")?;
  form.set_refs(extrude::PROFILE, vec![RefValue::Profile(profile.reference)]);
  form.set_text(extrude::DISTANCE, "12 mm");
  shell.viewport.show_view_fitted(StandardView::Isometric, false);
  reached(ready(&form).await, "the extrude preview")
}

async fn load_parts(shell: &Shell) -> Result<(), String> {
  crate::session::drive::load_demo(&shell.session, "parts");
  let loaded = wait_for(|| {
    shell.session.document().timeline().len() == 2
      && shell.session.model().is_some_and(|model| model.is_complete())
      && shell.viewport.body_count() == 1
  })
  .await;
  shell.viewport.show_view_fitted(StandardView::Isometric, false);
  sleep(400).await;
  reached(loaded, "the parts demo")
}

async fn fillet_dialog(shell: &Shell) -> Result<(), String> {
  load_parts(shell).await?;
  let (panel, form) = open(shell, "fillet").await.ok_or("the Fillet dialog did not open")?;
  let item = crate::smoke_modify::top_item(shell).ok_or("the block has no top face")?;
  panel.set_select(dressup::EDGES, true);
  sleep(300).await;
  shell.viewport.selection().set([item]);
  reached(
    wait_for(|| form.values().refs(dressup::EDGES).len() == 4).await,
    "the four edges of the top face",
  )?;
  panel.set_select(dressup::EDGES, false);
  form.set_text(dressup::SIZE, "1 mm");
  reached(ready(&form).await, "the fillet preview")
}

async fn timeline(shell: &Shell) -> Result<(), String> {
  load_parts(shell).await
}

async fn parameters_dialog(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  no_dialog(shell).await?;
  ParametersDialog::present(&shell.session, &shell.window);
  reached(
    wait_for(|| ParametersDialog::open().is_some()).await,
    "the Parameters dialog",
  )?;
  shown(shell, "the Parameters dialog").await
}

/// The settings window (Ctrl+, in the application), opened with its action.
async fn settings_window(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  no_dialog(shell).await?;
  gtk::prelude::ActionGroupExt::activate_action(&shell.window, "settings", None);
  shown(shell, "the Settings window").await
}

/// The page of the keyboard shortcuts inside the settings window.
async fn shortcuts_page(shell: &Shell) -> Result<(), String> {
  settings_window(shell).await?;
  let dialog = SettingsDialog::open().ok_or("the Settings window is not open")?;
  dialog.open_shortcuts();
  reached(
    wait_for(|| dialog.shortcuts_shown()).await,
    "the page of the keyboard shortcuts",
  )?;
  sleep(1200).await;
  Ok(())
}

/// The bracket with both bodies selected: the Create/Edit bar with Join, Cut and Intersect enabled (two solid bodies).
async fn edit_bar(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  let (plate, block) = bodies(shell).ok_or("the demo has no two bodies")?;
  shell
    .viewport
    .selection()
    .set([SelectionItem::Body(plate), SelectionItem::Body(block)]);
  let shown = wait_for(|| {
    shell.tools.edit_bar_buttons().is_some_and(|buttons| {
      buttons
        .iter()
        .any(|button| button.id.starts_with("combine-") && button.enabled)
    })
  })
  .await;
  reached(shown, "the Create/Edit bar with Join, Cut and Intersect enabled")?;
  // The bar went missing only at this window size (1280x800); the dark share of the window's own rendering is what
  // tells a drawn bar from one that is placed but skipped by a frame.
  let drawn =
    wait_for(|| crate::smoke_input::dark_share(shell, "daidalos-edit-bar").is_some_and(|share| share > 0.5)).await;
  reached(drawn, "the Create/Edit bar drawn")?;
  sleep(300).await;
  Ok(())
}

/// The browser with a group that holds another group (named as the owner would) and both bodies in the inner one.
async fn groups(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  let browser = &shell.browser_panel;
  let keys: Vec<RowKey> = shell
    .session
    .document()
    .bodies()
    .iter()
    .map(|body| RowKey::Body(body.id))
    .collect();
  browser.pick_rows(&keys);
  browser.new_group();
  let inner = shell.session.document().groups().first().ok_or("no group was made")?.id;
  browser.edit_changed(&RowKey::UserGroup(inner), "Mounting parts");
  browser.commit_rename();
  browser.new_group_in(Group::Bodies);
  let outer = shell.session.document().groups().get(1).ok_or("no second group")?.id;
  browser.edit_changed(&RowKey::UserGroup(outer), "Housing");
  browser.commit_rename();
  let tree = browser.dropped(
    &RowKey::UserGroup(outer),
    &browser
      .drag_payload(&RowKey::UserGroup(inner))
      .ok_or("no drag payload")?,
  );
  reached(tree, "the inner group dropped on the outer group")?;
  browser.pick_rows(&[RowKey::UserGroup(outer)]);
  sleep(600).await;
  Ok(())
}

/// Waits until no dialog is on the window any more (one that is still closing would swallow the next one).
async fn no_dialog(shell: &Shell) -> Result<(), String> {
  reached(
    wait_for(|| shell.window.visible_dialog().is_none()).await,
    "the window without a dialog",
  )
}

/// Waits until the dialog is the window's visible dialog and mapped, then until its opening animation is over
/// (libadwaita 1.5 has no signal for it).
async fn shown(shell: &Shell, what: &str) -> Result<(), String> {
  let ready = wait_for(|| {
    shell
      .window
      .visible_dialog()
      .is_some_and(|dialog| dialog.child().is_some_and(|child| child.is_mapped()))
  })
  .await;
  reached(ready, what)?;
  sleep(1200).await;
  Ok(())
}

async fn export_dialog(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  no_dialog(shell).await?;
  let dialog = ExportDialog::new(shell.transfer.export_inputs(), |_| {});
  dialog.present(&shell.window);
  reached(wait_for(|| ExportDialog::open().is_some()).await, "the Export dialog")?;
  shown(shell, "the Export dialog").await
}

/// A temporary STL of the document for the import dialog: a fixed file name in a folder of this run, so that no process
/// id shows in the image.
fn temp_stl() -> Result<std::path::PathBuf, String> {
  let folder = std::env::temp_dir().join(format!("daidalos-screenshots-{}", std::process::id()));
  std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
  Ok(folder.join("bracket.stl"))
}

/// Exports the document to a temporary STL and reads it back as the import preview; the file is removed again.
async fn stl_preview(shell: &Shell) -> Result<daidalos_io::import::ImportPreview, String> {
  let mut draft = ExportDraft::new(false);
  draft.format = ExportFormat::StlBinary;
  let request = ExportRequest {
    draft,
    selected: Vec::new(),
  };
  let path = temp_stl()?;
  let prepared = shell.transfer.prepare(&request).await?;
  write(prepared, &path).await?;
  let preview = read_import(&path, Unit::Mm).await;
  if let Err(error) = std::fs::remove_file(&path) {
    eprintln!("daidalos: temporary file not removed: {error}");
  }
  if let Some(folder) = path.parent() {
    let _ = std::fs::remove_dir(folder);
  }
  preview
}

async fn import_dialog(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  let preview = stl_preview(shell).await;
  no_dialog(shell).await?;
  let dialog = ImportDialog::new(preview?, |_| {});
  dialog.present(&shell.window);
  reached(wait_for(|| ImportDialog::open().is_some()).await, "the Import dialog")?;
  shown(shell, "the Import dialog").await
}

async fn measure_card(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  let (_, block) = bodies(shell).ok_or("the demo has no two bodies")?;
  let faces = measure_faces(shell, block).ok_or("the block has no left and right face")?;
  show_measure(shell, faces, block).await;
  Ok(())
}

async fn browser(shell: &Shell) -> Result<(), String> {
  reached(load_bracket(shell).await, "the bracket demo")?;
  let (plate, _) = bodies(shell).ok_or("the demo has no two bodies")?;
  shell.viewport.selection().set([SelectionItem::Body(plate)]);
  sleep(400).await;
  Ok(())
}

/// Drives the application into the state of `scene`.
pub async fn enter(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::EmptyDocument => empty_document(shell).await,
    Scene::SketchConstraints => sketch_constraints(shell).await,
    Scene::SizeBoxes => size_boxes(shell).await,
    Scene::Extrude => extrude_dialog(shell).await,
    Scene::Fillet => fillet_dialog(shell).await,
    Scene::Timeline => timeline(shell).await,
    other => enter_other(shell, other).await,
  }
}

/// The scenes of the menu, the sketch buttons, the tool dialogs and the panels.
async fn enter_other(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::NewSketch => new_sketch(shell).await,
    Scene::CreateMenu => create_menu(shell).await,
    other if super::tools::handles(other) => super::tools::enter(shell, other).await,
    other => enter_document_tool(shell, other).await,
  }
}

/// The scenes of the dialogs and panels that work on the bracket demo.
async fn enter_document_tool(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::Parameters => parameters_dialog(shell).await,
    Scene::Export => export_dialog(shell).await,
    Scene::Import => import_dialog(shell).await,
    Scene::Measure => measure_card(shell).await,
    other => enter_panel(shell, other).await,
  }
}

/// The scenes of the settings window, the Create/Edit bar and the browser.
async fn enter_panel(shell: &Shell, scene: Scene) -> Result<(), String> {
  match scene {
    Scene::Settings => settings_window(shell).await,
    Scene::Shortcuts => shortcuts_page(shell).await,
    Scene::EditBar => edit_bar(shell).await,
    Scene::Groups => groups(shell).await,
    _ => browser(shell).await,
  }
}

/// New Sketch from the menu with nothing selected: the buttons that ask for the plane.
async fn new_sketch(shell: &Shell) -> Result<(), String> {
  empty_document(shell).await?;
  shell.viewport.selection().clear();
  ActionGroupExt::activate_action(&shell.window, "tool-sketch", None);
  let asking =
    wait_for(|| shell.tools.active_tool() == Some("sketch") && shell.tools.palette_buttons() == Some(3)).await;
  sleep(300).await;
  reached(asking, "the plane buttons of New Sketch")
}

/// The open Create/Edit menu over an empty document.
async fn create_menu(shell: &Shell) -> Result<(), String> {
  empty_document(shell).await?;
  let button = super::render::create_button(shell).ok_or("the header has no Create button")?;
  button.popup();
  reached(
    wait_for(|| {
      button
        .popover()
        .is_some_and(|popover| popover.is_mapped() && popover.width() > 0)
    })
    .await,
    "the open Create/Edit menu",
  )?;
  sleep(800).await;
  Ok(())
}

/// Puts the application back into a neutral state after the image of `scene` was taken.
pub async fn leave(shell: &Shell, scene: Scene) {
  match scene {
    Scene::SketchConstraints => crate::smoke_constraints::leave(shell).await,
    Scene::SizeBoxes => {
      press_escape(shell);
      press_escape(shell);
      crate::smoke_constraints::leave(shell).await;
    }
    Scene::Extrude | Scene::Fillet | Scene::NewSketch => {
      press_escape(shell);
      wait_for(|| shell.tools.active_tool().is_none()).await;
    }
    other => leave_other(shell, other).await,
  }
  sleep(300).await;
}

async fn leave_other(shell: &Shell, scene: Scene) {
  match scene {
    Scene::CreateMenu => {
      super::render::create_button(shell)
        .iter()
        .for_each(|button| button.popdown());
      sleep(400).await;
    }
    Scene::Measure => {
      shell.measure.set_active(false);
      shell.viewport.selection().clear();
    }
    Scene::Browser | Scene::Properties | Scene::EditBar | Scene::Groups => {
      shell.viewport.selection().clear();
    }
    other if super::tools::handles(other) => super::tools::leave(shell).await,
    other => close_dialog(other),
  }
}

/// Closes the dialog of `scene`, if it has one.
fn close_dialog(scene: Scene) {
  match scene {
    Scene::Parameters => ParametersDialog::open().iter().for_each(|dialog| dialog.dismiss()),
    Scene::Settings | Scene::Shortcuts => SettingsDialog::open().iter().for_each(|dialog| dialog.dismiss()),
    Scene::Export => ExportDialog::open().iter().for_each(|dialog| dialog.dismiss()),
    Scene::Import => ImportDialog::open().iter().for_each(|dialog| dialog.dismiss()),
    _ => {}
  }
}
