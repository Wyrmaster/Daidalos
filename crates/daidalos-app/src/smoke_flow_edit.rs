//! The Create/Edit bar and Combine in the context menus, with real pointer input (T-97, AC-20.2 to AC-20.4, AC-21.1 to
//! AC-21.3): a real click on every button of the bar opens its dialog, Join, Cut and Intersect open the Combine dialog with
//! the selected bodies taken over and the operation set, the bar leaves while a sketch is open, and Join works from the bar,
//! from the viewport's context menu and from the browser's. Runs with the plate and the block of the flow in the document.

use adw::prelude::*;

use crate::forms::combine;
use crate::smoke::{Report, sleep};
use crate::smoke_features::Dialog;
use crate::smoke_flow::{CTRL, SHIFT, selected, world_pixel};
use crate::smoke_flow_picks::{
  Solid, block_top, close, conclude, describe, has_volume, near, plate_top, solids, steps,
};
use crate::smoke_flow_tools::field;
use crate::smoke_input::{RealInput, centre, find};
use crate::smoke_panels::wait_for;
use crate::tools::builtin::{COMBINE_CUT, COMBINE_INTERSECT, COMBINE_JOIN, SKETCH};
use crate::tools::context_menu::selected_bodies;
use crate::tools::edit_bar::EditButton;
use crate::viewport::selection::PickFilter;
use crate::window::Shell;

type Ctx<'a> = (&'a Shell, &'a RealInput, &'a Report);

fn check(report: &Report, text: &str, passed: bool) {
  report.borrow_mut().check(&format!("flow: {text}"), passed);
}

/// The mapped button of the bar of the tool `id` (found by the widget name the bar gives it).
pub(crate) fn bar_widget(shell: &Shell, id: &str) -> Option<gtk::Widget> {
  let name = format!("edit-bar-{id}");
  find(shell.window.upcast_ref(), &|widget| {
    widget.is::<gtk::Button>() && widget.widget_name() == name
  })
}

/// A button of the bar, its centre in window coordinates.
fn bar_centre(shell: &Shell, button: &EditButton) -> Option<(f64, f64)> {
  bar_widget(shell, button.id).and_then(|widget| centre(shell, &widget))
}

/// The mapped entry of a menu popover with this text.
pub(crate) fn menu_entry(shell: &Shell, text: &str) -> Option<gtk::Widget> {
  find(shell.window.upcast_ref(), &|widget| {
    widget.type_().name() == "GtkModelButton"
      && widget
        .property::<Option<String>>("text")
        .is_some_and(|label| label.replace('_', "") == text)
  })
}

/// Waits for the bar to hold buttons and returns them.
async fn bar_buttons(shell: &Shell) -> Vec<EditButton> {
  wait_for(|| shell.tools.edit_bar_buttons().is_some()).await;
  shell.tools.edit_bar_buttons().unwrap_or_default()
}

/// The plate and the block selected as whole bodies with real clicks: a double click on the plate, Ctrl+Shift+click on the block.
pub(crate) async fn select_both(ctx: Ctx<'_>) -> bool {
  let (shell, input, _) = ctx;
  shell.viewport.selection().clear();
  shell.viewport.settle_camera();
  let (Some(plate), Some(block)) = (world_pixel(shell, plate_top()), world_pixel(shell, block_top())) else {
    return false;
  };
  input.double_click(plate).await;
  input.click_with_all(block, &[CTRL, SHIFT]).await;
  wait_for(|| selected_bodies(&selected(shell)).len() == 2).await
}

/// The open Combine dialog with the selected bodies taken over and the operation set (AC-20.3, AC-21.2).
async fn combine_opened(ctx: Ctx<'_>, tool: &'static str, (what, operation): (&str, usize)) -> Option<Dialog> {
  let (shell, _, report) = ctx;
  let opened = wait_for(|| shell.tools.active_tool() == Some(tool) && shell.tools.form_panel().is_some()).await;
  sleep(300).await;
  let dialog = shell.tools.form_panel().zip(shell.tools.form());
  let held = dialog.as_ref().map(|(_, form)| {
    let values = form.values();
    (
      field_len(&dialog, combine::TARGET),
      field_len(&dialog, combine::TOOLS),
      values.choice(combine::OPERATION),
    )
  });
  check(
    report,
    &format!(
      "{what}: the Combine dialog opens with target, tool and operation taken over ({held:?}, wanted (1, 1, {operation}))"
    ),
    opened && held == Some((1, 1, operation)),
  );
  dialog
}

fn field_len(dialog: &Option<Dialog>, id: &str) -> usize {
  dialog.as_ref().map_or(0, |dialog| field(dialog, id).len())
}

/// Join was started somehow: check the take-over, that nothing ran yet, and confirm.
async fn confirm_join(ctx: Ctx<'_>, what: &str, before: usize) {
  let Some(dialog) = combine_opened(ctx, COMBINE_JOIN, (what, 0)).await else {
    return;
  };
  check(
    ctx.2,
    &format!(
      "{what}: nothing ran before the owner confirms (steps {before} -> {})",
      steps(ctx.0)
    ),
    steps(ctx.0) == before,
  );
  let right = |found: &[Solid]| found.len() == 1 && near(found[0].volume, 5000.0);
  conclude(
    ctx,
    (&dialog, COMBINE_JOIN, before),
    (
      &format!("{what}: the plate and the block are one body of 5000 mm3"),
      &right,
    ),
  )
  .await;
}

/// Every enabled button of the bar opens its dialog with a real click (the sketch button and the Combine buttons have
/// their own checks).
async fn every_button(ctx: Ctx<'_>, buttons: &[EditButton]) {
  let (shell, input, report) = ctx;
  let mut failed = Vec::new();
  let mut leaked = Vec::new();
  let mut opened = 0;
  for button in buttons.iter().filter(|button| button.enabled && !is_special(button.id)) {
    shell.viewport.selection().clear();
    let at = bar_centre(shell, button);
    if let Some(at) = at {
      input.click(at).await;
    }
    let started = wait_for(|| shell.tools.active_tool() == Some(button.id) && shell.tools.form_panel().is_some()).await;
    if started {
      opened += 1;
    } else {
      failed.push(button.id);
    }
    close(shell, input).await;
    if shell.viewport.pick_filter() != PickFilter::Smart {
      leaked.push(button.id);
    }
  }
  check(
    report,
    &format!(
      "the bar: a real click on each of its enabled buttons opens its dialog ({opened} opened, failed: {failed:?})"
    ),
    opened > 0 && failed.is_empty(),
  );
  check(
    report,
    &format!("the bar: closing a dialog with Escape leaves the pick filter as it was (left behind by: {leaked:?})"),
    leaked.is_empty(),
  );
}

fn is_special(id: &str) -> bool {
  id == SKETCH || id.starts_with("combine-")
}

/// The buttons are all there, and each one is enabled as its tool says; a disabled one says why (AC-20.2, AC-20.4).
fn bar_contents(ctx: Ctx<'_>, buttons: &[EditButton]) {
  let (_, _, report) = ctx;
  let registry = crate::tools::builtin::registry();
  let wanted: Vec<&str> = registry.bar_defs().map(|def| def.id).collect();
  let ids: Vec<&str> = buttons.iter().map(|button| button.id).collect();
  check(
    report,
    &format!("the bar has a button for every tool, Combine as Join, Cut and Intersect ({ids:?})"),
    ids == wanted,
  );
  bar_states(ctx, buttons);
}

/// The tooltip of Extrude has its shortcut.
fn shortcut_tip(report: &Report, buttons: &[EditButton]) {
  let keys = buttons.iter().any(|button| {
    button.id == "extrude" && {
      let tip = button.tip.to_lowercase();
      tip.contains("ctrl+shift+x") || tip.contains("shift+ctrl+x")
    }
  });
  let tip = buttons
    .iter()
    .find(|button| button.id == "extrude")
    .map(|button| button.tip.clone());
  check(
    report,
    &format!("the bar: the tooltip of Extrude has its shortcut ({tip:?})"),
    keys,
  );
}

/// Each button is enabled as its tool says, is on the screen and states what a disabled one needs.
fn bar_states(ctx: Ctx<'_>, buttons: &[EditButton]) {
  let (shell, _, report) = ctx;
  let registry = crate::tools::builtin::registry();
  let snapshot = shell.session.snapshot();
  let agrees = registry.bar_defs().all(|def| {
    buttons
      .iter()
      .find(|button| button.id == def.id)
      .is_some_and(|button| button.enabled == (def.enabled)(&snapshot))
  });
  check(
    report,
    "the bar: a button is enabled exactly when its tool can run",
    agrees,
  );
  let on_screen = buttons
    .iter()
    .all(|button| bar_widget(shell, button.id).is_some_and(|widget| widget.is_sensitive() == button.enabled));
  check(
    report,
    "the bar: every button is on the screen with its tooltip, disabled ones greyed out",
    on_screen,
  );
  let silent = buttons
    .iter()
    .filter(|button| !button.enabled)
    .all(|button| button.tip.contains(": Needs"));
  check(
    report,
    "the bar: a disabled button says in its tooltip what it needs",
    silent,
  );
  shortcut_tip(report, buttons);
}

/// A real click on the bar button of the tool `id`.
async fn click_bar(ctx: Ctx<'_>, buttons: &[EditButton], id: &str) {
  let at = buttons
    .iter()
    .find(|button| button.id == id)
    .and_then(|button| bar_centre(ctx.0, button));
  if let Some(at) = at {
    ctx.1.click(at).await;
  }
}

/// Both bodies selected: the bar is placed with its buttons and dark in the window's rendering (the bar went missing in exactly this state).
async fn bar_painted_with_both(ctx: Ctx<'_>) {
  let (shell, _, _) = ctx;
  select_both(ctx).await;
  sleep(800).await;
  check(
    ctx.2,
    "with both bodies selected the bar is placed and its Join button is mapped",
    crate::smoke_input::class_mapped(shell, "daidalos-edit-bar") && bar_widget(shell, COMBINE_JOIN).is_some(),
  );
  // Only the pixels of the window's own renderer tell a drawn bar from one that a frame skipped (T-138 reverted).
  // The bug shows only at the 1280x800 screenshot window size, so the screenshot run (`scenes::edit_bar` waits on
  // the dark share) is the guard for it; this check covers the window size of the flow.
  let share = crate::smoke_input::dark_share(shell, "daidalos-edit-bar");
  check(
    ctx.2,
    &format!("with both bodies selected the bar is dark in the window's own rendering (dark share {share:?})"),
    share.is_some_and(|share| share > 0.5),
  );
}

/// Join, Cut and Intersect from the bar with the two bodies selected: the dialog with the operation set; Join is confirmed.
async fn combine_buttons(ctx: Ctx<'_>, buttons: &[EditButton]) {
  let (shell, input, _) = ctx;
  bar_painted_with_both(ctx).await;
  for (id, operation) in [(COMBINE_CUT, 1), (COMBINE_INTERSECT, 2)] {
    select_both(ctx).await;
    click_bar(ctx, buttons, id).await;
    combine_opened(ctx, id, (&format!("the bar, {id}"), operation)).await;
    close(shell, input).await;
  }
  select_both(ctx).await;
  let before = steps(shell);
  click_bar(ctx, buttons, COMBINE_JOIN).await;
  confirm_join(ctx, "the bar, Join", before).await;
}

/// Waits for Join to start or the "Discard changes?" question to appear, and answers Discard.
pub(crate) async fn answer_discard_question(shell: &Shell, input: &RealInput) -> bool {
  let asked = wait_for(|| {
    shell.tools.active_tool() == Some(COMBINE_JOIN) || crate::smoke_input::button_labelled(shell, "Discard").is_some()
  })
  .await;
  if crate::smoke_flow::press_button(shell, input, "Discard").await {
    wait_for(|| shell.tools.active_tool() == Some(COMBINE_JOIN)).await;
  }
  asked
}

/// A dialog is open and two bodies are selected: Join replaces it, after the discard question when the dialog had changes
/// (the selection may have filled a field of the open dialog).
async fn join_over_open_dialog(ctx: Ctx<'_>, buttons: &[EditButton]) {
  let (shell, input, report) = ctx;
  select_both(ctx).await;
  click_bar(ctx, buttons, "extrude").await;
  wait_for(|| shell.tools.active_tool() == Some("extrude") && shell.tools.form_panel().is_some()).await;
  sleep(300).await;
  click_bar(ctx, buttons, COMBINE_JOIN).await;
  let asked = answer_discard_question(shell, input).await;
  let opened = shell.tools.active_tool() == Some(COMBINE_JOIN);
  check(
    report,
    &format!("the bar: Join with another dialog open asks first or replaces it (answered {asked}, Join open {opened})"),
    asked && opened,
  );
  close(shell, input).await;
}

/// The bar leaves while a sketch is open and comes back (AC-20.4).
async fn hidden_in_sketch(ctx: Ctx<'_>, buttons: &[EditButton]) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  click_bar(ctx, buttons, SKETCH).await;
  let started = wait_for(|| shell.tools.active_tool() == Some(SKETCH)).await;
  let gone = wait_for(|| shell.tools.edit_bar_buttons().is_none()).await;
  check(
    report,
    &format!(
      "the bar: a real click on New Sketch starts it (started {started}) and the bar is hidden while it is open ({gone})"
    ),
    started && gone && !crate::smoke_input::class_mapped(shell, "daidalos-edit-bar"),
  );
  for _ in 0..4 {
    if shell.tools.active_tool().is_none() {
      break;
    }
    if let Some(area) = crate::smoke_input::viewport_area(shell) {
      area.grab_focus();
    }
    input.key(crate::smoke_flow::ESCAPE).await;
    sleep(300).await;
  }
  let back = wait_for(|| shell.tools.edit_bar_buttons().is_some()).await;
  check(
    report,
    "the bar: it is back when the sketch is closed",
    back && shell.tools.active_tool().is_none(),
  );
  shell.viewport.selection().clear();
}

/// A right click on the plate with both bodies selected: the three entries; Join is chosen and confirmed (AC-21.1, AC-21.2).
async fn viewport_menu(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let selected = select_both(ctx).await;
  let Some(plate) = world_pixel(shell, plate_top()) else {
    return;
  };
  input.right_click(plate).await;
  let shown = wait_for(|| menu_entry(shell, "Join").is_some()).await;
  let all = ["Join", "Cut", "Intersect"]
    .iter()
    .all(|label| menu_entry(shell, label).is_some());
  check(
    report,
    &format!(
      "the viewport menu: a real right click on a body of two selected shows Join, Cut and Intersect (selected {selected}, shown {shown}, all {all})"
    ),
    selected && shown && all,
  );
  let before = steps(shell);
  if let Some(at) = menu_entry(shell, "Join").and_then(|entry| centre(shell, &entry)) {
    input.click_in_popup(at).await;
  }
  confirm_join(ctx, "the viewport menu, Join", before).await;
}

/// With one body selected the menu has no combine entries (AC-21.3).
async fn viewport_menu_single(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let Some(plate) = world_pixel(shell, plate_top()) else {
    return;
  };
  input.double_click(plate).await;
  input.right_click(plate).await;
  sleep(400).await;
  let one = selected_bodies(&selected(shell)).len() == 1;
  check(
    report,
    &format!(
      "the viewport menu: with one body selected a right click shows no Join, Cut or Intersect (one selected {one})"
    ),
    one && menu_entry(shell, "Join").is_none(),
  );
  shell.viewport.selection().clear();
}

/// The centre of the browser row of the first body.
fn first_body_row(shell: &Shell) -> Option<(f64, f64)> {
  let document = shell.session.document();
  let name = document.bodies().first().map(|body| body.name.clone())?;
  let label = find(shell.window.upcast_ref(), &|widget| {
    widget
      .downcast_ref::<gtk::Label>()
      .is_some_and(|label| label.text() == name)
  })?;
  centre(shell, &label)
}

/// The browser's menu on the row of a selected body (AC-21.1, AC-21.2).
async fn browser_menu(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let selected = select_both(ctx).await;
  sleep(300).await;
  let row = first_body_row(shell);
  if let Some(at) = row {
    input.right_click(at).await;
  }
  let shown = wait_for(|| menu_entry(shell, "Join").is_some()).await;
  let all = ["Join", "Cut", "Intersect"]
    .iter()
    .all(|label| menu_entry(shell, label).is_some());
  check(
    report,
    &format!(
      "the browser menu: a real right click on a selected body's row shows Join, Cut and Intersect (selected {selected}, row {row:?}, all {all})"
    ),
    selected && shown && all,
  );
  let before = steps(shell);
  if let Some(at) = menu_entry(shell, "Join").and_then(|entry| centre(shell, &entry)) {
    input.click_in_popup(at).await;
  }
  confirm_join(ctx, "the browser menu, Join", before).await;
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  let ctx = (shell, input, report);
  let buttons = bar_buttons(shell).await;
  bar_contents(ctx, &buttons);
  every_button(ctx, &buttons).await;
  combine_buttons(ctx, &buttons).await;
  join_over_open_dialog(ctx, &buttons).await;
  hidden_in_sketch(ctx, &buttons).await;
  viewport_menu(ctx).await;
  viewport_menu_single(ctx).await;
  browser_menu(ctx).await;
  let left = solids(shell);
  check(
    report,
    &format!(
      "after the bar and the menus the model holds the plate and the block again ({})",
      describe(&left)
    ),
    left.len() == 2 && has_volume(&left, 4000.0) && has_volume(&left, 1000.0),
  );
}
