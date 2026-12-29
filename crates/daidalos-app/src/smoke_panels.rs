//! The panels part of the smoke run (T-32): the browser, the properties panel and the measure tool on the demo bracket,
//! through the session (the same path the window's own actions take), with screenshots of the whole window.

use std::time::Duration;

use daidalos_model::document::BodyId;
use gtk::gio::prelude::FileExt;

use crate::browser::rows::BadgeKind;
use crate::session::{Group, RowKey};
use crate::smoke::{Report, screenshot_retry, sleep};
use crate::viewport::geometry::BodyGeometry;
use crate::viewport::pose::StandardView;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;

/// How long the checks wait for something that happens on a worker thread.
const PATIENCE: Duration = Duration::from_secs(15);

/// Waits until `done` holds; false after `PATIENCE`.
pub async fn wait_for(done: impl Fn() -> bool) -> bool {
  let steps = PATIENCE.as_millis() / 50;
  for _ in 0..steps {
    if done() {
      return true;
    }
    sleep(50).await;
  }
  done()
}

/// The volume of the demo plate from its dimensions: 80 x 40 x 6 with four corners of radius 4, two through holes of
/// diameter 7 and a 16 x 16 x 3 pocket.
pub fn plate_volume() -> f64 {
  let rounded_area = 80.0 * 40.0 - 16.0 * (4.0 - std::f64::consts::PI);
  let holes = 2.0 * std::f64::consts::PI * 3.5 * 3.5 * 6.0;
  rounded_area * 6.0 - holes - 16.0 * 16.0 * 3.0
}

fn leading_number(text: &str) -> Option<f64> {
  text.split_whitespace().next().and_then(|word| word.parse().ok())
}

fn shown_line(shell: &Shell, label: &str) -> Option<String> {
  let shown = shell.properties_panel.shown()?;
  shown
    .sections
    .iter()
    .flat_map(|section| &section.lines)
    .find(|line| line.label == label)
    .map(|line| line.value.clone())
}

fn measured(shell: &Shell, label: &str) -> Option<String> {
  shell
    .measure
    .result()
    .lines
    .into_iter()
    .find(|line| line.label == label)
    .map(|line| line.value)
}

/// The bodies of the demo: the plate (first) and the block (second).
pub(crate) fn bodies(shell: &Shell) -> Option<(BodyId, BodyId)> {
  let ids: Vec<BodyId> = shell.session.document().bodies().iter().map(|body| body.id).collect();
  Some((*ids.first()?, *ids.get(1)?))
}

/// The index of the face of `geometry` whose flat normal is `direction`.
fn face_facing(geometry: &BodyGeometry, direction: [f32; 3]) -> Option<u32> {
  geometry
    .face_marks
    .iter()
    .position(|mark| {
      mark
        .normal
        .is_some_and(|n| n.iter().zip(direction).map(|(a, b)| a * b).sum::<f32>() > 0.99)
    })
    .map(|index| index as u32)
}

async fn check_browser(shell: &Shell, report: &Report) {
  let browser = &shell.browser_panel;
  let titles = browser.titles();
  let count = |group: Group| browser.row(&RowKey::Group(group)).and_then(|row| row.detail);
  let mut report = report.borrow_mut();
  report.check(
    "browser: bodies, sketches and parameters are listed in groups",
    count(Group::Bodies).as_deref() == Some("2")
      && count(Group::Sketches).as_deref() == Some("3")
      && count(Group::Parameters).as_deref() == Some("4")
      && count(Group::Construction).is_none(),
  );
  report.check(
    "browser: one row per item below its header",
    titles.len() == 3 + 2 + 3 + 4 && titles.first().map(String::as_str) == Some("Bodies"),
  );
  report.check(
    "browser: the empty-state page is not shown",
    shell.browser_panel.widget.visible_child_name().as_deref() == Some("list"),
  );
}

async fn check_rename(shell: &Shell, report: &Report, (plate, _): (BodyId, BodyId)) {
  let key = RowKey::Body(plate);
  let browser = &shell.browser_panel;
  browser.begin_rename(&key);
  let clash = browser.edit_changed(&key, "Block");
  let fine = browser.edit_changed(&key, "Plate");
  browser.commit_rename();
  sleep(100).await;
  let mut report = report.borrow_mut();
  report.check(
    "browser: a duplicate name is refused inline with the model's message",
    clash
      .flatten()
      .is_some_and(|message| message.contains("already in use")),
  );
  report.check("browser: a free name passes the inline check", fine == Some(None));
  report.check(
    "browser: renaming a body through the field changes the row and the document",
    browser.row(&key).is_some_and(|row| row.title == "Plate")
      && shell.session.name_of(&key).as_deref() == Some("Plate"),
  );
  report.check(
    "browser: the widget of the row shows the new name",
    browser.shown().iter().any(|(title, _)| title == "Plate")
      && !browser.shown().iter().any(|(title, _)| title == "Bracket"),
  );
  report.check(
    "session: the rename is an undo entry",
    shell.session.undo_label().as_deref() == Some("Rename to 'Plate'"),
  );
}

async fn check_selection_sync(shell: &Shell, report: &Report, (plate, block): (BodyId, BodyId)) {
  shell.viewport.selection().set([SelectionItem::Body(block)]);
  let from_viewport = shell.browser_panel.selected_keys() == vec![RowKey::Body(block)];
  shell.browser_panel.pick_row(&RowKey::Body(plate));
  let from_browser = shell.viewport.selection().items() == vec![SelectionItem::Body(plate)];
  shell
    .viewport
    .selection()
    .set([SelectionItem::Face { body: block, index: 0 }]);
  let owner_row = shell.browser_panel.selected_keys() == vec![RowKey::Body(block)];
  let mut report = report.borrow_mut();
  report.check(
    "browser: a body selected in the viewport highlights its row",
    from_viewport,
  );
  report.check("browser: picking a row selects the body in the viewport", from_browser);
  report.check("browser: a selected face highlights the row of its body", owner_row);
}

async fn check_properties(shell: &Shell, report: &Report, (plate, _): (BodyId, BodyId)) {
  shell.viewport.selection().set([SelectionItem::Body(plate)]);
  let ready = wait_for(|| shown_line(shell, "Volume").is_some_and(|text| !text.contains('\u{2026}'))).await;
  let volume = shown_line(shell, "Volume").and_then(|text| leading_number(&text));
  let expected = plate_volume();
  let mut report = report.borrow_mut();
  report.check("properties: the volume of the plate arrives", ready);
  report.check(
    &format!("properties: the volume equals the analytic {expected:.2} mm3 (within 0.05 %)"),
    volume.is_some_and(|volume| ((volume - expected) / expected).abs() < 5e-4),
  );
  report.check(
    "properties: area, size and the bounding box corners are listed",
    ["Surface area", "Size", "Minimum", "Maximum"]
      .iter()
      .all(|label| shown_line(shell, label).is_some()),
  );
  report.check(
    "properties: the size is 80 x 40 x 6 mm",
    shown_line(shell, "Size").as_deref() == Some("80 \u{d7} 40 \u{d7} 6 mm"),
  );
}

async fn check_face_and_row_properties(shell: &Shell, report: &Report, (_, block): (BodyId, BodyId)) {
  let Some(geometry) = shell.viewport.geometry(block) else {
    report
      .borrow_mut()
      .check("smoke: the block has tessellated geometry for the face checks", false);
    return;
  };
  let Some(top) = face_facing(&geometry, [0.0, 0.0, 1.0]) else {
    report.borrow_mut().check("smoke: the block has a top face", false);
    return;
  };
  shell.viewport.selection().set([SelectionItem::Face {
    body: block,
    index: top,
  }]);
  let area = shown_line(shell, "Area");
  shell.viewport.selection().clear();
  shell.session.set_focus(Some(RowKey::Parameter("bore".into())));
  let value = shown_line(shell, "Value");
  let expression = shown_line(shell, "Expression");
  shell.session.set_focus(None);
  shell.viewport.selection().clear();
  let nothing = shell.properties_panel.shown().is_none();
  let mut report = report.borrow_mut();
  report.check(
    "properties: the top face of the block is a 14 x 14 plane of 196 mm2",
    area.as_deref() == Some("196 mm\u{b2}"),
  );
  report.check(
    "properties: a parameter shows its expression and value",
    expression.as_deref() == Some("7 mm") && value.as_deref() == Some("7 mm"),
  );
  report.check("properties: nothing selected shows the empty state", nothing);
}

async fn check_measure(shell: &Shell, report: &Report, (_, block): (BodyId, BodyId)) {
  let Some(geometry) = shell.viewport.geometry(block) else {
    report.borrow_mut().check(
      "smoke: the block has tessellated geometry for the measure checks",
      false,
    );
    return;
  };
  let (Some(left), Some(right), Some(top)) = (
    face_facing(&geometry, [-1.0, 0.0, 0.0]),
    face_facing(&geometry, [1.0, 0.0, 0.0]),
    face_facing(&geometry, [0.0, 0.0, 1.0]),
  ) else {
    report
      .borrow_mut()
      .check("smoke: the block has a left, a right and a top face", false);
    return;
  };
  let face = |index| SelectionItem::Face { body: block, index };
  shell.measure.set_active(true);
  shell.viewport.selection().set([face(left), face(right)]);
  let ready = wait_for(|| measured(shell, "Distance").is_some()).await;
  let distance = measured(shell, "Distance");
  let angle = measured(shell, "Angle");
  let normals = measured(shell, "Angle of the normals");
  shell.viewport.selection().set([face(left), face(top)]);
  let angled = wait_for(|| measured(shell, "Angle").as_deref() == Some("90\u{b0}")).await;
  let mut report = report.borrow_mut();
  report.check(
    "measure: the card shows while the tool is on",
    shell.measure.card_visible() && shell.measure.is_active(),
  );
  report.check("measure: two faces give a distance", ready);
  report.check(
    "measure: the faces of the 14 mm block are 14 mm apart",
    distance.as_deref() == Some("14 mm"),
  );
  report.check(
    "measure: opposite faces are parallel (0 degrees) with normals 180 degrees apart",
    angle.as_deref() == Some("0\u{b0}") && normals.as_deref() == Some("180\u{b0}"),
  );
  report.check("measure: adjacent faces meet at 90 degrees", angled);
}

async fn check_measure_end(shell: &Shell, report: &Report) {
  let (plate, block) = bodies(shell).unwrap_or((BodyId(1), BodyId(2)));
  shell
    .viewport
    .selection()
    .set([SelectionItem::Body(plate), SelectionItem::Body(block)]);
  let ready = wait_for(|| measured(shell, "Distance").as_deref() == Some("10 mm")).await;
  let size = measured(shell, "Bounding box");
  let copy_text = shell.measure.result().text();
  shell.measure.set_active(false);
  let mut report = report.borrow_mut();
  report.check(
    "measure: two solid bodies are 10 mm apart (the kernel's distance, exact)",
    ready,
  );
  report.check(
    "measure: the bounding box of both bodies is 104 x 40 x 20 mm",
    size.as_deref() == Some("104 \u{d7} 40 \u{d7} 20 mm"),
  );
  report.check(
    "measure: the card text has one line per number",
    copy_text.lines().count() >= 5,
  );
  report.check(
    "measure: switching it off hides the card",
    !shell.measure.card_visible(),
  );
  report.check(
    "measure: the tool left the selection alone",
    shell.viewport.selection().len() == 2,
  );
}

async fn check_visibility(shell: &Shell, report: &Report, (_, block): (BodyId, BodyId)) {
  let key = RowKey::Body(block);
  shell.browser_panel.toggle_eye(&key);
  sleep(100).await;
  let hidden = !shell.viewport.visible_bodies().contains(&block);
  let eye = shell.browser_panel.row(&key).and_then(|row| row.eye);
  let closed_eye = shell
    .browser_panel
    .shown()
    .iter()
    .any(|(title, icon)| title == "Block" && icon.as_deref() == Some("view-conceal-symbolic"));
  let hide_entry = shell.session.undo_label().as_deref() == Some("Hide 'Block'");
  shell.session.show_all();
  sleep(100).await;
  let shown = shell.viewport.visible_bodies().contains(&block);
  let mut report = report.borrow_mut();
  report.check(
    "browser: the eye hides the body in the viewport scene",
    hidden && eye == Some(false) && closed_eye,
  );
  report.check("browser: showing all brings it back", shown);
  report.check(
    "session: hiding a body is an undo entry and no rebuild",
    hide_entry && !shell.session.is_rebuilding(),
  );
}

/// What suppressing the pocket sketch did, seen from the session and the browser.
struct Suppressed {
  plan: Option<crate::session::DeletePlan>,
  done: bool,
  ended: bool,
  badge: Option<BadgeKind>,
  flagged: bool,
}

async fn suppress_pocket_sketch(shell: &Shell, key: &RowKey) -> Suppressed {
  let session = &shell.session;
  let plan = session.delete_plan(key);
  let done = session.set_suppressed(key, true).is_ok();
  let ended = wait_for(|| !session.is_rebuilding()).await;
  let badge = shell
    .browser_panel
    .row(key)
    .and_then(|row| row.badge)
    .map(|badge| badge.kind);
  let flagged = session
    .document()
    .timeline()
    .iter()
    .any(|step| step.name == "Pocket" && matches!(step.state, daidalos_model::document::StepState::Error(_)));
  Suppressed {
    plan,
    done,
    ended,
    badge,
    flagged,
  }
}

async fn check_suppress_and_delete(shell: &Shell, report: &Report) {
  let session = &shell.session;
  let Some(pocket) = session
    .document()
    .timeline()
    .iter()
    .find(|step| step.name == "Pocket sketch")
    .map(|step| step.id)
  else {
    report
      .borrow_mut()
      .check("smoke: the demo has a Pocket sketch step", false);
    return;
  };
  let suppressed = suppress_pocket_sketch(shell, &RowKey::Step(pocket)).await;
  session.undo();
  let restored = wait_for(|| !session.is_rebuilding()).await;
  let mut report = report.borrow_mut();
  report.check(
    "session: a delete names the step that depends on the sketch",
    suppressed
      .plan
      .is_some_and(|plan| plan.dependents == ["Pocket".to_string()]),
  );
  report.check(
    "session: suppressing a sketch rebuilds and the browser row gets a badge",
    suppressed.done && suppressed.ended && suppressed.badge == Some(BadgeKind::Suppressed),
  );
  report.check(
    "session: the step that used it is flagged by the rebuild",
    suppressed.flagged,
  );
  report.check(
    "session: undo restores it and the rebuild runs again",
    restored && session.model().is_some_and(|model| model.is_complete()),
  );
}

async fn use_scheme(scheme: adw::ColorScheme) {
  adw::StyleManager::default().set_color_scheme(scheme);
  sleep(400).await;
}

/// Screenshots of the whole window in both colour schemes: the demo, a selected body, a measure card.
async fn screenshots(shell: &Shell, report: &Report, (plate, block): (BodyId, BodyId)) {
  shell.viewport.show_view_fitted(StandardView::Isometric, false);
  for (scheme, name) in [
    (adw::ColorScheme::ForceDark, "dark"),
    (adw::ColorScheme::ForceLight, "light"),
  ] {
    use_scheme(scheme).await;
    shell.viewport.selection().clear();
    sleep(300).await;
    screenshot_retry(shell, report, &format!("panels-demo-{name}")).await;
    shell.viewport.selection().set([SelectionItem::Body(plate)]);
    wait_for(|| shown_line(shell, "Volume").is_some_and(|text| !text.contains('\u{2026}'))).await;
    sleep(300).await;
    screenshot_retry(shell, report, &format!("panels-selected-{name}")).await;
    measure_shot(shell, report, block, name).await;
  }
}

/// Switches the measure tool on with the two faces of `block` picked and waits for the distance.
pub(crate) async fn show_measure(shell: &Shell, (left, right): (u32, u32), block: BodyId) {
  shell.measure.set_active(true);
  shell.viewport.selection().set([
    SelectionItem::Face {
      body: block,
      index: left,
    },
    SelectionItem::Face {
      body: block,
      index: right,
    },
  ]);
  wait_for(|| measured(shell, "Distance").is_some()).await;
}

/// The left and right faces of the block that the measure card is shown for.
pub(crate) fn measure_faces(shell: &Shell, block: BodyId) -> Option<(u32, u32)> {
  let geometry = shell.viewport.geometry(block)?;
  Some((
    face_facing(&geometry, [-1.0, 0.0, 0.0])?,
    face_facing(&geometry, [1.0, 0.0, 0.0])?,
  ))
}

async fn measure_shot(shell: &Shell, report: &Report, block: BodyId, name: &str) {
  let Some(faces) = measure_faces(shell, block) else {
    report.borrow_mut().check(
      "smoke: the block has left and right faces for the measure screenshot",
      false,
    );
    return;
  };
  show_measure(shell, faces, block).await;
  sleep(400).await;
  screenshot_retry(shell, report, &format!("panels-measure-{name}")).await;
  shell.measure.set_active(false);
  shell.viewport.selection().clear();
}

/// Loads the demo into the session when the viewport part did not (no GL), and waits for the model.
pub(crate) async fn ensure_demo(shell: &Shell) -> bool {
  if shell.session.document().bodies().is_empty() {
    crate::session::drive::load_demo(&shell.session, "bracket");
  }
  let ready =
    wait_for(|| shell.session.model().is_some_and(|model| model.is_complete()) && !shell.session.is_rebuilding()).await;
  ready && wait_for(|| shell.viewport.body_count() == 2 && shell.viewport.is_complete()).await
}

/// The checks of the browser and the session.
async fn browser_checks(shell: &Shell, report: &Report, ids: (BodyId, BodyId)) {
  check_browser(shell, report).await;
  check_rename(shell, report, ids).await;
  check_selection_sync(shell, report, ids).await;
}

/// The checks of the properties panel and the measure tool.
async fn panel_checks(shell: &Shell, report: &Report, ids: (BodyId, BodyId)) {
  check_properties(shell, report, ids).await;
  check_face_and_row_properties(shell, report, ids).await;
  check_measure(shell, report, ids).await;
  check_measure_end(shell, report).await;
}

/// Whether an icon is in the icon theme (compiled into the binary) and is not the missing-icon fallback.
pub fn icon_found(name: &str) -> bool {
  gtk::gdk::Display::default().is_some_and(|display| {
    let theme = gtk::IconTheme::for_display(&display);
    let icon = theme.lookup_icon(
      name,
      &[],
      16,
      1,
      gtk::TextDirection::None,
      gtk::IconLookupFlags::empty(),
    );
    theme.has_icon(name) && icon.file().is_some_and(|file| file.uri().contains(name))
  })
}

/// The custom icons (the Measure button and the sketch palette) are found in the icon theme.
fn check_icon(report: &Report) {
  report.borrow_mut().check(
    "icons: the Measure icon is in the icon theme and is not the missing-icon fallback",
    icon_found("daidalos-measure-symbolic"),
  );
  let names = [
    "line",
    "rectangle",
    "rectangle-center",
    "circle",
    "circle-3p",
    "arc-3p",
    "arc-center",
    "ellipse",
    "polygon",
    "point",
    "spline",
    "grid",
    "construction",
    "look-at",
    "coincident",
    "horizontal",
    "vertical",
    "parallel",
    "perpendicular",
    "tangent",
    "equal",
    "concentric",
    "midpoint",
    "symmetric",
    "fix",
    "dimension",
    "distance",
    "radius",
    "diameter",
    "angle",
    "constraints",
    "dimensions",
    "glyphs",
    "trim",
    "extend",
    "offset",
    "mirror",
    "pattern-rect",
    "pattern-circ",
    "fillet",
    "chamfer",
    "project",
    "modify",
    "snap",
  ];
  let missing: Vec<&str> = names
    .into_iter()
    .filter(|name| !icon_found(&format!("daidalos-sketch-{name}-symbolic")))
    .collect();
  report.borrow_mut().check(
    "icons: all 44 sketch palette icons (drawing, constraint, dimension and edit tools) are in the icon theme",
    missing.is_empty(),
  );
}

pub async fn run(shell: &Shell, report: &Report) {
  check_icon(report);
  let loaded = ensure_demo(shell).await;
  report
    .borrow_mut()
    .check("panels: the demo is in the session and the viewport", loaded);
  let Some(ids) = bodies(shell).filter(|_| loaded) else {
    return;
  };
  shell.viewport.clear_selection();
  report.borrow_mut().check(
    "session: the demo is loaded with an empty history and the asset store is empty",
    !shell.session.can_undo() && shell.session.assets().snapshot().is_empty(),
  );
  browser_checks(shell, report, ids).await;
  panel_checks(shell, report, ids).await;
  check_visibility(shell, report, ids).await;
  check_suppress_and_delete(shell, report).await;
  screenshots(shell, report, ids).await;
  use_scheme(adw::ColorScheme::Default).await;
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_analytic_plate_volume_is_what_the_dimensions_say() {
    assert!((plate_volume() - 17_887.8).abs() < 0.1, "{}", plate_volume());
  }

  #[test]
  fn numbers_are_read_from_the_front_of_a_value() {
    assert_eq!(leading_number("4000 mm\u{b3} (4 cm\u{b3})"), Some(4000.0));
    assert_eq!(leading_number("\u{2026}"), None);
  }
}
