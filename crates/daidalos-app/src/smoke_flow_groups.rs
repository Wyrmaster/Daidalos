//! Groups of the browser with the real tools (T-114, FR-24, AC-24.10): a group of both bodies, another group that holds
//! it, the outer one picked and scaled with the real Scale dialog, every body checked, then saved, loaded again and the
//! tree checked. The rows are picked through the browser's own functions (the list is not clicked with the pointer);
//! the dialog is opened and finished with real keys and clicks as in the other flow parts.
//!
//! Limits: real pointer drags of rows (the GTK drag and drop gesture) and Ctrl+clicks on the list are NOT driven by real
//! pointer events here; the list selection is set the way those clicks would (`pick_rows`, which also selects the rows
//! inside a selected group, as the list does), and a drop is made through `Browser::dropped`.

use crate::browser::Browser;
use crate::files::Files;
use crate::forms::transform;
use crate::smoke::Report;
use crate::smoke_flow::CTRL;
use crate::smoke_flow_picks::{Solid, conclude, has_volume, near, quiet, solids, steps};
use crate::smoke_flow_tools::{click_toggle, field, open_with};
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::viewport::selection::SelectionItem;
use crate::window::Shell;
use daidalos_model::document::{BodyId, Document, GroupId, GroupItem};
use std::path::Path;
use std::rc::Rc;

use crate::session::{Group, RowKey};

/// Alt_L and C: the Scale accelerator (Ctrl+Alt+C).
const ALT: u32 = 0xffe9;
const KEY_C: u32 = 0x63;

fn bodies(shell: &Shell) -> Vec<BodyId> {
  shell.session.document().bodies().iter().map(|body| body.id).collect()
}

/// The centre of the box that holds all solids.
fn common_centre(found: &[Solid]) -> [f64; 3] {
  let mut centre = [0.0; 3];
  for (axis, value) in centre.iter_mut().enumerate() {
    let low = found.iter().map(|solid| solid.min[axis]).fold(f64::MAX, f64::min);
    let high = found.iter().map(|solid| solid.max[axis]).fold(f64::MIN, f64::max);
    *value = (low + high) / 2.0;
  }
  centre
}

/// Renames the group that was just made (its rename field is open) the way typing and Enter would.
fn name_group(browser: &Browser, key: &RowKey, name: &str) {
  browser.edit_changed(key, name);
  browser.commit_rename();
}

/// Makes the two groups: the bodies in the first, the first in a second. Returns (inner, outer).
fn make_groups(shell: &Shell, report: &Report) -> Option<(GroupId, GroupId)> {
  let browser = &shell.browser_panel;
  let keys: Vec<RowKey> = bodies(shell).into_iter().map(RowKey::Body).collect();
  browser.pick_rows(&keys);
  browser.new_group();
  let inner = shell.session.document().groups().first()?.id;
  name_group(browser, &RowKey::UserGroup(inner), "Inner");
  browser.new_group_in(Group::Bodies);
  let outer = shell.session.document().groups().get(1)?.id;
  name_group(browser, &RowKey::UserGroup(outer), "Outer");
  // The list selects the rows inside a selected group too: [Inner, both bodies] must still drag as Inner alone.
  let mut rows = vec![RowKey::UserGroup(inner)];
  rows.extend(keys.iter().cloned());
  browser.pick_rows(&rows);
  let text = browser.drag_payload(&RowKey::UserGroup(inner))?;
  let carried = crate::browser::drag_carries(&text);
  report.borrow_mut().check(
    &format!("flow: groups, dragging the selected group row carries only the group ({carried:?})"),
    carried == [format!("g{}", inner.0)],
  );
  // Ctrl+click on one body of the selected group (the list keeps the group row selected) deselects just that body.
  if let Some(second) = keys.get(1) {
    let both = [RowKey::UserGroup(inner), second.clone()];
    browser.pick_rows(&both);
    let items = shell.viewport.selection().items();
    report.borrow_mut().check(
      &format!("flow: groups, deselecting one body of the selected group leaves only the other picked ({items:?})"),
      items.len() == 1 && matches!(second, RowKey::Body(id) if items == [SelectionItem::Body(*id)]),
    );
  }
  let dropped = browser.dropped(&RowKey::UserGroup(outer), &text);
  let document = shell.session.document();
  report.borrow_mut().check(
    &format!(
      "flow: groups, the bodies are in 'Inner', 'Inner' was dropped on 'Outer' (dropped {dropped}, parent {:?}, rows {:?})",
      document.parent_of_group(inner),
      browser.titles()
    ),
    dropped
      && document.parent_of_group(inner) == Some(outer)
      && document.group_bodies(outer).is_ok_and(|found| found.len() == 2),
  );
  Some((inner, outer))
}

/// The outer group is picked in the browser while the Scale dialog's body field listens; factor 2 about the common
/// centre scales every body and keeps the centre of them all.
async fn scale_outer(shell: &Shell, input: &RealInput, report: &Report, outer: GroupId) {
  let Some(dialog) = open_with(shell, input, "scale", (&[CTRL, ALT], KEY_C)).await else {
    report.borrow_mut().check("flow: groups, the Scale dialog opens", false);
    return;
  };
  let before = steps(shell);
  let found = solids(shell);
  let centre = common_centre(&found);
  let volume: f64 = found.iter().map(|solid| solid.volume).sum();
  quiet(&dialog).await;
  click_toggle(shell, input, &dialog, transform::BODIES).await;
  shell.browser_panel.pick_row(&RowKey::UserGroup(outer));
  let taken = wait_for(|| field(&dialog, transform::BODIES).len() == 2).await;
  report.borrow_mut().check(
    &format!(
      "flow: groups, picking the outer group fills the body field with both bodies (field {:?})",
      field(&dialog, transform::BODIES)
    ),
    taken,
  );
  dialog.1.set_text(transform::FACTOR, "2");
  let right = move |after: &[Solid]| {
    let now = common_centre(after);
    after.len() == 2
      && near(after.iter().map(|solid| solid.volume).sum::<f64>(), volume * 8.0)
      && has_volume(after, 8000.0)
      && (0..3).all(|axis| (now[axis] - centre[axis]).abs() < 0.01)
  };
  conclude(
    (shell, input, report),
    (&dialog, "scale", before),
    (
      "every body of the group is twice as large about their common centre",
      &right,
    ),
  )
  .await;
}

/// Whether the document has the two groups as made: 'Outer' at the top and 'Inner' below it (a moved group becomes the last sibling), both bodies inside.
fn has_tree(document: &Document, outer: GroupId) -> bool {
  let shape: Vec<(&str, Option<GroupId>)> = document
    .groups()
    .iter()
    .map(|group| (group.name.as_str(), group.parent))
    .collect();
  document.group_bodies(outer).is_ok_and(|found| found.len() == 2) && shape == [("Outer", None), ("Inner", Some(outer))]
}

/// Writes the project, starts a new one and opens the file again; returns whether it was written.
async fn round_trip(shell: &Shell, files: &Rc<Files>, target: &Path) -> bool {
  let written = files.write_to(target).await;
  gtk::prelude::ActionGroupExt::activate_action(&shell.window, "new", None);
  wait_for(|| shell.session.document().groups().is_empty()).await;
  files.open_file(target).await;
  written
}

/// Save, new, open: the tree is as it was.
async fn save_and_reload(shell: &Shell, report: &Report, outer: GroupId) {
  let Some(files) = shell.files.clone() else {
    report
      .borrow_mut()
      .check("flow: groups, the window has file handling", false);
    return;
  };
  let target = std::env::temp_dir().join(format!("daidalos-smoke-groups-{}.daidalos", std::process::id()));
  let saved = shell.session.document();
  let titles = shell.browser_panel.titles();
  let written = round_trip(shell, &files, &target).await;
  let same = wait_for(|| *shell.session.document() == *saved).await;
  let rebuilt = wait_for(|| shell.session.current_model().is_some_and(|model| model.is_complete())).await;
  let tree = has_tree(&shell.session.document(), outer);
  let rows = wait_for(|| shell.browser_panel.titles() == titles).await;
  report.borrow_mut().check(
    &format!(
      "flow: groups, saved and loaded again the tree is as it was (written {written}, same document {same}, rebuilt \
      {rebuilt}, groups {tree}, rows {:?} wanted {titles:?})",
      shell.browser_panel.titles()
    ),
    written && same && rebuilt && tree && rows,
  );
  if let Err(error) = std::fs::remove_file(&target) {
    eprintln!("daidalos: smoke file not removed: {error}");
  }
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  shell.viewport.selection().clear();
  let Some((inner, outer)) = make_groups(shell, report) else {
    report
      .borrow_mut()
      .check("flow: groups, the two groups are made", false);
    return;
  };
  scale_outer(shell, input, report, outer).await;
  save_and_reload(shell, report, outer).await;
  for id in [outer, inner] {
    let _ = shell.session.delete(&RowKey::UserGroup(id));
  }
  let ungrouped = shell
    .session
    .document()
    .group_of(GroupItem::Body(bodies(shell)[0]))
    .is_none();
  report.borrow_mut().check(
    "flow: groups, ungrouping both leaves every body where it was",
    ungrouped && shell.session.document().groups().is_empty(),
  );
}
