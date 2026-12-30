//! The rest of the audit: the viewport (camera, selection, cube, keys), Measure and Properties, every dialog of the Create
//! menu, Edit Feature, Export and Import, the unsaved-changes questions and Quit.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use daidalos_io::export::ExportFormat;
use daidalos_model::document::StepKind;
use daidalos_model::expr::Unit;
use glam::Vec2;

use super::audit::Audit;
use super::drive::{idle, labelled};
use super::table::{ask_and_answer, check_parameters, check_settings, press_in_dialog};
use super::widgets::{all_of, button_with_icon, header_widget, press, press_key_on, scroll};
use crate::smoke::sleep;
use crate::smoke_panels::wait_for;
use crate::tools::builtin;
use crate::transfer::export_dialog::{ExportDialog, PickRow};
use crate::transfer::export_draft::{ExportDraft, ExportRequest};
use crate::transfer::import_dialog::ImportDialog;
use crate::transfer::{read_import, write};
use crate::viewport::selection::SelectionItem;

fn first_body(audit: &Audit) -> Option<daidalos_model::document::BodyId> {
  audit.probe.session().document().bodies().first().map(|body| body.id)
}

/// Both ends of the first body's box are inside the viewport widget after a fit.
fn fitted(audit: &Audit) -> bool {
  let viewport = audit.probe.viewport();
  let (width, height) = (viewport.widget.width() as f32, viewport.widget.height() as f32);
  [glam::Vec3::new(-15.0, -10.0, 0.0), glam::Vec3::new(15.0, 10.0, 5.0)]
    .into_iter()
    .all(|corner| {
      viewport
        .project(corner)
        .is_some_and(|at| at.x >= 0.0 && at.y >= 0.0 && at.x <= width && at.y <= height)
    })
}

/// The camera: zoom to fit, zoom to selection, the scroll controller, the view cube.
async fn camera(audit: &Audit) {
  let viewport = audit.probe.viewport();
  audit.act("win.view-top", None);
  viewport.settle_camera();
  audit.act("win.view-fit", None);
  viewport.settle_camera();
  audit.ran(
    "win.view-fit",
    "Zoom to Fit brings the whole body into the viewport",
    fitted(audit),
  );
  if let Some(body) = first_body(audit) {
    viewport.selection().set([SelectionItem::Body(body)]);
  }
  audit.act("win.view-fit-selection", None);
  viewport.settle_camera();
  audit.ran(
    "win.view-fit-selection",
    "Zoom to Selection brings the selected body into the viewport",
    fitted(audit),
  );
  let before = viewport.camera().pose();
  let used = scroll(&viewport.widget, 0.0, 6.0);
  audit.ran(
    "viewport.scroll",
    "the scroll controller of the viewport moves the camera",
    used && viewport.camera().pose() != before,
  );
  let area = all_of::<gtk::GLArea>(&audit.window).into_iter().next();
  let size = area.map_or(Vec2::ZERO, |area| Vec2::new(area.width() as f32, area.height() as f32));
  let (origin, side) = crate::viewport::cube::cube_rect(size);
  audit.act("win.view-front", None);
  viewport.settle_camera();
  let before = viewport.camera().pose();
  // On the strip along the top rim of the front face: the edge between the front and the top side.
  let rim = crate::viewport::cube::CUBE_HALF_EXTENT;
  let hit = viewport.click_cube(origin + Vec2::new(side * 0.5, side * 0.5 * (1.0 - 0.9 / rim)));
  viewport.settle_camera();
  audit.ran(
    "viewport.cube",
    "a click on the view cube turns the camera to that side",
    hit && viewport.camera().pose() != before,
  );
}

/// Selection: Select All Bodies, Clear Selection, and the keys Ctrl+A and Escape on the viewport.
async fn selection(audit: &Audit) {
  let viewport = audit.probe.viewport();
  let area = all_of::<gtk::GLArea>(&audit.window).into_iter().next();
  // The bodies can be picked once their meshes are in the scene (slow on a loaded runner).
  wait_for(|| viewport.is_complete()).await;
  audit.act("win.select-none", None);
  let cleared = viewport.selection().is_empty();
  audit.act("win.select-all", None);
  let all = wait_for(|| !viewport.selection().is_empty()).await;
  audit.ran("win.select-all", "Select All Bodies selects the bodies", cleared && all);
  audit.act("win.select-none", None);
  audit.ran(
    "win.select-none",
    "Clear Selection empties the selection",
    viewport.selection().is_empty(),
  );
  let Some(area) = area else {
    audit.cannot("key.ctrl-a", "the viewport has no GLArea in this run");
    return;
  };
  let control = gtk::gdk::ModifierType::CONTROL_MASK;
  let used = press_key_on(&area, gtk::gdk::unicode_to_keyval('a' as u32), control);
  let selected = wait_for(|| !viewport.selection().is_empty()).await;
  let esc = press_key_on(
    &area,
    gtk::gdk::Key::Escape.into_glib(),
    gtk::gdk::ModifierType::empty(),
  );
  audit.ran(
    "key.ctrl-a",
    "Ctrl+A on the viewport selects all bodies and Escape clears the selection",
    used && selected && esc && viewport.selection().is_empty(),
  );
}

use gtk::glib::translate::IntoGlib;

/// Measure through the header button, Properties through the selection.
async fn measure_and_properties(audit: &Audit) {
  let (measure, viewport, properties) = (audit.probe.measure(), audit.probe.viewport(), audit.probe.properties());
  let Some(body) = first_body(audit) else {
    return;
  };
  viewport.selection().set([SelectionItem::Body(body)]);
  let shown = wait_for(|| properties.shown().is_some_and(|shown| !shown.sections.is_empty())).await;
  audit.ran(
    "panel.properties",
    "selecting a body fills the Properties panel with sections",
    shown,
  );
  let pressed = header_widget(&audit.window, "Measure").is_some_and(|button| press(&button));
  let result = wait_for(|| !measure.result().text().is_empty()).await;
  audit.ran(
    "win.measure",
    "the Measure header button switches the tool on and the card measures the selected body",
    pressed && measure.is_active() && measure.card_visible() && result,
  );
  if let Some(copy) = button_with_icon(&audit.window, "edit-copy-symbolic") {
    audit.ran(
      "measure.copy",
      "the copy button of the card is there and can be pressed",
      press(&copy),
    );
  }
  press(&header_widget(&audit.window, "Measure").expect("measure button"));
  audit.ran(
    "win.measure",
    "pressing Measure again switches the tool off",
    !measure.is_active(),
  );
  viewport.selection().clear();
}

/// Every tool of the Create/Edit menu: the action is enabled as its predicate says, and an enabled one opens and cancels.
async fn dialogs(audit: &Audit) {
  let tools = audit.probe.tools();
  let registry = builtin::registry();
  for def in registry.defs() {
    if def.id == builtin::SKETCH {
      continue;
    }
    let name = format!("win.tool-{}", def.id);
    let allowed = (def.enabled)(&audit.probe.session().snapshot());
    if !allowed {
      audit.ran(
        &name,
        "is disabled while the document lacks what it needs",
        !audit.is_enabled(&name),
      );
      continue;
    }
    audit.act(&name, None);
    let opened = wait_for(|| tools.active_tool() == Some(def.id) && tools.form_panel().is_some()).await;
    sleep(150).await;
    let cancelled = labelled(audit, "Cancel");
    let closed = wait_for(|| tools.active_tool().is_none()).await;
    audit.ran(
      &name,
      &format!(
        "{} opens its dialog and Cancel closes it (opened {opened}, enabled {})",
        def.label,
        audit.is_enabled(&name)
      ),
      audit.is_enabled(&name) && opened && cancelled && closed,
    );
    idle(audit).await;
  }
}

/// Edit Feature of the fillet step, and Escape closing the dialog.
async fn edit_step(audit: &Audit) {
  let tools = audit.probe.tools();
  let session = audit.probe.session();
  let Some(step) = session
    .document()
    .timeline()
    .iter()
    .find(|step| matches!(step.kind, StepKind::Fillet(_)))
    .map(|step| step.id)
  else {
    return;
  };
  audit.act("win.edit-step", Some(&step.0.to_variant()));
  let opened = wait_for(|| tools.active_tool() == Some(builtin::FILLET)).await;
  let escaped = super::widgets::press_named(&audit.window, gtk::gdk::Key::Escape);
  let closed = wait_for(|| tools.active_tool().is_none()).await;
  audit.ran(
    "win.edit-step",
    "Edit Feature reopens the Fillet dialog of the step and Escape closes it",
    opened && escaped && closed,
  );
}

fn temp(extension: &str) -> PathBuf {
  std::env::temp_dir().join(format!("daidalos-audit-{}.{extension}", std::process::id()))
}

fn remove(path: &Path) {
  if let Err(error) = std::fs::remove_file(path) {
    eprintln!("daidalos: audit file not removed: {error}");
  }
}

/// The Export dialog from `win.export`: its rows change what is shown and Cancel closes it.
async fn export_dialog(audit: &Audit) {
  audit.act("win.export", None);
  let opened = wait_for(|| ExportDialog::open().is_some()).await;
  sleep(300).await;
  let Some(dialog) = ExportDialog::open() else {
    audit.ran("win.export", "Export opens the dialog", false);
    return;
  };
  dialog.pick(PickRow::Format, 2);
  let step_hides_quality = dialog.shown() == (false, false);
  dialog.pick(PickRow::Format, 0);
  let cancelled = press_in_dialog(audit, "Cancel");
  let closed = wait_for(|| ExportDialog::open().is_none()).await;
  audit.ran(
    "win.export",
    "Export opens the dialog, the format row changes what is shown, Cancel closes it",
    opened && step_hides_quality && cancelled && closed,
  );
}

/// The body written in `format` through the dialog-free steps; the path when it worked.
async fn export_as(audit: &Audit, format: ExportFormat, extension: &str) -> Option<PathBuf> {
  let mut draft = ExportDraft::new(false);
  draft.format = format;
  let request = ExportRequest {
    draft,
    selected: Vec::new(),
  };
  let path = temp(extension);
  let written = match audit.probe.transfer().prepare(&request).await {
    Ok(prepared) => write(prepared, &path).await.map(|summary| summary.parts.len()),
    Err(message) => Err(message),
  };
  let worked = written == Ok(1) && path.metadata().is_ok_and(|meta| meta.len() > 100);
  audit.ran(
    &format!("export.{extension}"),
    &format!("the body exports to {extension} (result {written:?})"),
    worked,
  );
  worked.then_some(path)
}

/// The three export formats; the STL is kept for the import.
async fn export(audit: &Audit) -> Option<PathBuf> {
  export_dialog(audit).await;
  audit.cannot(
    "dialog.export.choose",
    "the Export button opens a native file chooser (portal); the steps after it are driven through prepare/write",
  );
  for (format, extension) in [(ExportFormat::ThreeMf, "3mf"), (ExportFormat::Step, "step")] {
    export_as(audit, format, extension)
      .await
      .iter()
      .for_each(|path| remove(path));
  }
  export_as(audit, ExportFormat::StlBinary, "stl").await
}

/// Import of the exported STL through its dialog: the size is read, Import adds a body as one undo step.
async fn import(audit: &Audit, stl: &Path) {
  let (transfer, session) = (audit.probe.transfer(), audit.probe.session());
  let before = session.document().bodies().len();
  let Ok(preview) = read_import(stl, Unit::Mm).await else {
    audit.ran("win.import", "the exported STL is read for import", false);
    return;
  };
  let dialog = ImportDialog::new(preview, move |preview| transfer.import_later(preview, None));
  dialog.present(&audit.window);
  sleep(300).await;
  let sized = dialog.size_shown().contains("30");
  let pressed = press_in_dialog(audit, "Import");
  let closed = wait_for(|| ImportDialog::open().is_none()).await;
  let added = wait_for(|| session.document().bodies().len() == before + 1).await;
  audit.ran(
    "win.import",
    "the Import dialog shows the size, Import adds the mesh body as one undo step",
    sized && pressed && closed && added && session.undo_label().is_some_and(|label| label.starts_with("Import ")),
  );
  audit.cannot(
    "dialog.import.choose",
    "win.import opens a native file chooser first; the dialog after it is driven directly",
  );
  remove(stl);
}

/// Opens the document's first sketch for editing, so that it is open when the next question is asked.
async fn open_first_sketch(audit: &Audit) {
  let sketch = audit.probe.session().document().timeline().first().map(|step| step.id);
  if let Some(sketch) = sketch {
    audit.probe.timeline().run(crate::timeline::MenuAction::Edit, sketch);
    wait_for(|| audit.probe.tools().active_tool() == Some("sketch")).await;
  }
}

/// Quit with unsaved changes asks first; Cancel keeps the window.
async fn quit_asks(audit: &Audit) {
  let (asked, cancelled) = ask_and_answer(audit, "app.quit", "Cancel").await;
  let (visible, asking) = (audit.window.is_visible(), audit.probe.files().is_asking());
  eprintln!("app.quit.dirty: asked {asked}, cancelled {cancelled}, visible {visible}, asking {asking}");
  audit.ran(
    "app.quit.dirty",
    "Quit with unsaved changes asks, and Cancel keeps the window open",
    asked && cancelled && visible,
  );
}

/// The unsaved-changes questions: New asks, Cancel keeps the document, Discard drops it (with a sketch open).
async fn unsaved(audit: &Audit) {
  let session = audit.probe.session();
  open_first_sketch(audit).await;
  let dirty = session.is_dirty();
  quit_asks(audit).await;
  let (asked, cancelled) = ask_and_answer(audit, "win.new", "Cancel").await;
  let kept = !session.document().timeline().is_empty();
  let (_, discarded) = ask_and_answer(audit, "win.new", "Discard").await;
  let emptied = wait_for(|| session.document().timeline().is_empty()).await;
  audit.ran(
    "state.new-in-sketch",
    "New while a sketch is open drops the sketch mode: no palette, hint or tool is left",
    emptied && super::states::plain(audit) && super::drive::hint(audit).is_none(),
  );
  audit.ran(
    "dialog.unsaved",
    &format!(
      "New on a changed document asks; Cancel keeps it, Discard empties it (dirty {dirty}, asked {asked}, cancelled {cancelled}, kept {kept}, discarded {discarded}, emptied {emptied})"
    ),
    dirty && asked && cancelled && kept && discarded && emptied,
  );
}

/// The actions that cannot be driven without a native chooser.
fn undrivable(audit: &Audit) {
  audit.cannot(
    "win.open",
    "opens a native file chooser; its result path is driven through Files::open_path",
  );
  audit.cannot(
    "win.save",
    "a first save opens a native chooser; the known-path write is driven through Save As",
  );
}

/// Save with a known path writes without a chooser (a rename in the browser makes the document dirty first).
async fn save(audit: &Audit) {
  let (session, files) = (audit.probe.session(), audit.probe.files());
  let renamed = super::scenario::rename_body(audit, "Bracket 2").await;
  let was_dirty = session.is_dirty();
  let pressed = header_widget(&audit.window, "Save").is_some_and(|button| press(&button));
  let saved = wait_for(|| !session.is_dirty()).await;
  audit.ran(
    "win.save",
    "the Save header button writes a project that has a file, without a chooser, and clears the unsaved mark",
    renamed && was_dirty && files.path().is_some_and(|path| path.exists()) && pressed && saved,
  );
}

/// Quit with a clean document closes the window; nothing may be awaited after this, the application ends.
pub fn quit(audit: &Audit) {
  // A text field that still has the focus when the window goes away crashes GTK's Wayland input-method code on the
  // next event of the compositor (a GTK defect, not ours), so the focus is dropped first.
  GtkWindowExt::set_focus(&audit.window, None::<&gtk::Widget>);
  audit.act("app.quit", None);
  audit.ran(
    "app.quit",
    "Quit on a document without changes closes the window without asking",
    !audit.window.is_visible(),
  );
}

/// The viewport, Measure and the dialogs of the Create/Edit menu.
async fn viewing(audit: &Audit) {
  camera(audit).await;
  selection(audit).await;
  measure_and_properties(audit).await;
  dialogs(audit).await;
  edit_step(audit).await;
}

/// Export, Import, Save and the Parameters dialog.
async fn exchanging(audit: &Audit) {
  if let Some(stl) = export(audit).await {
    import(audit, &stl).await;
  }
  save(audit).await;
  check_parameters(audit).await;
  check_settings(audit).await;
}

pub async fn run(audit: &Audit, saved: Option<PathBuf>) {
  viewing(audit).await;
  super::menus::run(audit).await;
  super::states::run(audit).await;
  exchanging(audit).await;
  unsaved(audit).await;
  undrivable(audit);
  saved.iter().for_each(|saved| remove(saved));
}
