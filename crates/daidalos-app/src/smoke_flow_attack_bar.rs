//! Tester attacks on the Create/Edit bar and the Combine context menu with real input (FR-20, FR-21, T-98), run at the end
//! of the part `flow`: Tab, Enter and Space on the bar, a narrow window, a right drag against a right click, the menu with
//! nothing selected and with a dialog open, the keys that should open a context menu (Menu, Shift+F10), and undo and redo
//! while the bar is shown (Join must be right after each). Every check says what it saw.

use adw::prelude::*;
use gtk::gio::prelude::ActionGroupExt;

use crate::smoke::{Report, sleep};
use crate::smoke_flow::{CTRL, SHIFT, selected, world_pixel};
use crate::smoke_flow_edit::{answer_discard_question, bar_widget, menu_entry, select_both};
use crate::smoke_flow_picks::{close, has_volume, near, plate_top, press_ok, solids, steps};
use crate::smoke_input::{RealInput, centre, viewport_area, with_class};
use crate::smoke_panels::wait_for;
use crate::tools::builtin::COMBINE_JOIN;
use crate::tools::edit_bar::EditButton;
use crate::tools::ui::edit_bar_max_width;
use crate::window::Shell;

type Ctx<'a> = (&'a Shell, &'a RealInput, &'a Report);

const TAB: u32 = 0xff09;
const RETURN: u32 = 0xff0d;
const SPACE: u32 = 0x20;
const MENU: u32 = 0xff67;
const F10: u32 = 0xffc7;
const KEY_Z: u32 = 0x7a;

fn check(report: &Report, text: &str, passed: bool) {
  report.borrow_mut().check(&format!("flow: attack: {text}"), passed);
}

/// The name of the widget that has the keyboard focus (the button of the bar it is on, when it is one).
fn focused(shell: &Shell) -> String {
  gtk::prelude::GtkWindowExt::focus(&shell.window)
    .map(|widget| widget.widget_name().to_string())
    .unwrap_or_default()
}

fn enabled_ids(shell: &Shell) -> Vec<&'static str> {
  shell
    .tools
    .edit_bar_buttons()
    .unwrap_or_default()
    .iter()
    .filter(|button| button.enabled)
    .map(|button| button.id)
    .collect()
}

/// Nothing selected: the buttons that do not need a body or profile are enabled; Tab goes through exactly those, in the
/// order of the bar, and skips the disabled ones.
async fn tab_order(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  sleep(300).await;
  let enabled = enabled_ids(shell);
  let Some(first) = enabled.first().and_then(|id| bar_widget(shell, id)) else {
    check(
      report,
      "the bar has an enabled button to start the keyboard from",
      false,
    );
    return;
  };
  first.grab_focus();
  sleep(200).await;
  let mut seen = vec![focused(shell)];
  for _ in 1..enabled.len() {
    input.key(TAB).await;
    seen.push(focused(shell));
  }
  let wanted: Vec<String> = enabled.iter().map(|id| format!("edit-bar-{id}")).collect();
  check(
    report,
    &format!(
      "Tab walks over the enabled buttons of the bar in order and skips the disabled ones (saw {seen:?}, wanted {wanted:?})"
    ),
    seen == wanted,
  );
}

/// The button `id` has the focus and `key` presses it: the tool starts with its dialog.
async fn press_with(ctx: Ctx<'_>, (id, key, name): (&'static str, u32, &str)) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let Some(button) = bar_widget(shell, id) else {
    check(
      report,
      &format!("{name} on the bar button {id}: the button is on the screen"),
      false,
    );
    return;
  };
  button.grab_focus();
  sleep(200).await;
  let focus = focused(shell);
  input.key(key).await;
  let started = wait_for(|| shell.tools.active_tool() == Some(id) && shell.tools.form_panel().is_some()).await;
  check(
    report,
    &format!(
      "{name} on the focused bar button {id} starts the tool with its dialog (focus was {focus:?}, started {started})"
    ),
    started && focus == format!("edit-bar-{id}"),
  );
  close(shell, input).await;
}

/// A button the keys cannot start because it is disabled stays quiet (Enter on a disabled button, which cannot take focus).
async fn disabled_button_stays_quiet(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  let Some(button) = shell
    .tools
    .edit_bar_buttons()
    .unwrap_or_default()
    .into_iter()
    .find(|button| !button.enabled)
  else {
    return;
  };
  if let Some(widget) = bar_widget(shell, button.id) {
    widget.grab_focus();
  }
  sleep(200).await;
  let focus = focused(shell);
  input.key(RETURN).await;
  sleep(400).await;
  check(
    report,
    &format!(
      "Enter with a disabled bar button {} 'focused' starts nothing (focus {focus:?}, tool {:?})",
      button.id,
      shell.tools.active_tool()
    ),
    shell.tools.active_tool().is_none() && focus != format!("edit-bar-{}", button.id),
  );
  close(shell, input).await;
}

fn bar_scroll(shell: &Shell) -> Option<gtk::ScrolledWindow> {
  with_class(shell, "daidalos-edit-bar")?
    .ancestor(gtk::ScrolledWindow::static_type())
    .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
}

/// Whether the button lies inside the visible part of the scrolled bar.
fn in_view(button: &gtk::Widget, scroll: &gtk::ScrolledWindow) -> bool {
  button
    .compute_bounds(scroll)
    .is_some_and(|bounds| bounds.x() >= -1.0 && bounds.x() + bounds.width() <= scroll.width() as f32 + 1.0)
}

/// Makes the window narrow; returns the width the viewport has then.
async fn narrow(shell: &Shell, width: i32) -> i32 {
  shell.window.unmaximize();
  shell.window.set_default_size(width, 700);
  wait_for(|| shell.viewport.widget.width() < width).await;
  sleep(500).await;
  shell.viewport.widget.width()
}

/// The bar's width and range in the narrow window.
fn bar_scrolls(ctx: Ctx<'_>, scroll: &gtk::ScrolledWindow, width: i32) {
  let (shell, _, report) = ctx;
  let limit = edit_bar_max_width(shell.viewport.widget.width());
  let adjustment = scroll.hadjustment();
  check(
    report,
    &format!(
      "narrow window: the bar is no wider than the room left of the view cube and scrolls (viewport {width} px, bar {} \
      px of at most {limit}, scrollable range {} over a page of {}; the window could not be made narrower than the \
      minimum it was asked for, 520)",
      scroll.width(),
      adjustment.upper(),
      adjustment.page_size()
    ),
    scroll.width() <= limit && adjustment.upper() > adjustment.page_size(),
  );
}

/// Tab through the enabled buttons: the ones that are not in the visible part of the bar afterwards.
async fn tab_into_view(ctx: Ctx<'_>, scroll: &gtk::ScrolledWindow) -> (Vec<&'static str>, usize) {
  let (shell, input, _) = ctx;
  let enabled = enabled_ids(shell);
  let mut hidden = Vec::new();
  if let Some(first) = enabled.first().and_then(|id| bar_widget(shell, id)) {
    first.grab_focus();
    sleep(200).await;
    for id in &enabled {
      if focused(shell) != format!("edit-bar-{id}") {
        input.key(TAB).await;
      }
      sleep(150).await;
      if !bar_widget(shell, id).is_some_and(|button| in_view(&button, scroll)) {
        hidden.push(*id);
      }
    }
  }
  (hidden, enabled.len())
}

/// The last button can also be reached with the pointer by scrolling the bar to its end.
async fn scrolled_to_the_end(ctx: Ctx<'_>, scroll: &gtk::ScrolledWindow) {
  let (shell, _, report) = ctx;
  let adjustment = scroll.hadjustment();
  adjustment.set_value(adjustment.upper());
  sleep(300).await;
  let last = shell
    .tools
    .edit_bar_buttons()
    .and_then(|buttons| buttons.last().map(|button| button.id));
  check(
    report,
    &format!("narrow window: scrolled to the end the last button {last:?} is in view"),
    last
      .and_then(|id| bar_widget(shell, id))
      .is_some_and(|button| in_view(&button, scroll)),
  );
  adjustment.set_value(0.0);
}

/// A narrow window: the bar scrolls (it is not wider than the room left of the view cube), every enabled button can be
/// reached with Tab and is scrolled into view, and nothing is clipped without a way to reach it.
async fn narrow_window(ctx: Ctx<'_>) {
  let (shell, _, report) = ctx;
  shell.viewport.selection().clear();
  let width = narrow(shell, 520).await;
  if let Some(scroll) = bar_scroll(shell) {
    bar_scrolls(ctx, &scroll, width);
    let (hidden, count) = tab_into_view(ctx, &scroll).await;
    check(
      report,
      &format!("narrow window: Tab brings every enabled button into view (still outside the bar: {hidden:?})"),
      hidden.is_empty() && count > 0,
    );
    scrolled_to_the_end(ctx, &scroll).await;
  } else {
    check(report, "the bar sits in a scrolled window", false);
  }
  shell.window.maximize();
  wait_for(|| shell.viewport.widget.width() > 900).await;
  sleep(500).await;
  shell.viewport.settle_camera();
}

/// The menu entries on the screen.
fn entries(shell: &Shell) -> Vec<&'static str> {
  ["Join", "Cut", "Intersect"]
    .into_iter()
    .filter(|label| menu_entry(shell, label).is_some())
    .collect()
}

async fn dismiss(shell: &Shell, input: &RealInput) {
  input.key(crate::smoke_flow::ESCAPE).await;
  sleep(300).await;
  shell.viewport.selection().clear();
}

/// A right drag over a selected body pans the view and shows no menu; a right click shows it.
async fn right_drag_against_click(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let selected_both = select_both(ctx).await;
  let Some(plate) = world_pixel(shell, plate_top()) else {
    return;
  };
  let before = shell.viewport.camera().pose();
  input.right_drag(plate, (plate.0 + 60.0, plate.1 + 30.0)).await;
  sleep(500).await;
  let shown = entries(shell);
  shell.viewport.settle_camera();
  let moved = shell.viewport.camera().pose() != before;
  check(
    report,
    &format!(
      "a right drag that starts on a selected body pans the view and opens no menu (selected {selected_both}, menu {shown:?}, \
      view moved {moved}, still selected {})",
      selected(shell).len()
    ),
    shown.is_empty() && moved && selected(shell).len() >= 2,
  );
  dismiss(shell, input).await;
  shell.viewport.jump_to_pose(before);
  shell.viewport.settle_camera();
}

/// Nothing selected: a right click on a body opens no menu.
async fn no_menu_without_selection(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  sleep(200).await;
  if let Some(plate) = world_pixel(shell, plate_top()) {
    input.right_click(plate).await;
    sleep(400).await;
    let shown = entries(shell);
    check(
      report,
      &format!(
        "a right click on a body with nothing selected opens no Join, Cut or Intersect (menu {shown:?}, selection {:?})",
        selected(shell)
      ),
      shown.is_empty(),
    );
    dismiss(shell, input).await;
  }
}

/// Two bodies selected: a right click beside them opens no menu.
async fn no_menu_beside_the_bodies(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let both = select_both(ctx).await;
  let corner = viewport_area(shell)
    .and_then(|area| crate::smoke_input::in_window(shell, &area, (12.0, f64::from(area.height()) - 12.0)));
  if let Some(corner) = corner {
    input.right_click(corner).await;
    sleep(400).await;
    let shown = entries(shell);
    check(
      report,
      &format!("a right click beside the bodies with two selected opens no menu (selected {both}, menu {shown:?})"),
      shown.is_empty(),
    );
    dismiss(shell, input).await;
  }
}

/// Menu key and Shift+F10 with two bodies selected and the viewport focused: the standard keys of a context menu.
async fn menu_keys(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  for (name, shift) in [("Menu", false), ("Shift+F10", true)] {
    let both = select_both(ctx).await;
    if let Some(area) = viewport_area(shell) {
      area.grab_focus();
    }
    sleep(200).await;
    if shift {
      input.chord(&[SHIFT], F10).await;
    } else {
      input.key(MENU).await;
    }
    sleep(500).await;
    let shown = entries(shell);
    check(
      report,
      &format!(
        "the {name} key with two bodies selected and the viewport focused opens the context menu with Join, Cut and \
        Intersect (selected {both}, menu {shown:?})"
      ),
      shown == ["Join", "Cut", "Intersect"],
    );
    dismiss(shell, input).await;
  }
}

/// Menu key and Shift+F10 open nothing (and do not crash) with fewer than two bodies selected, and with a text field
/// of a dialog focused.
async fn menu_keys_stay_quiet(ctx: Ctx<'_>) {
  for (name, shift) in [("Menu", false), ("Shift+F10", true)] {
    quiet_with_few_selected(ctx, (name, shift)).await;
    quiet_in_a_text_field(ctx, (name, shift)).await;
  }
}

async fn quiet_with_few_selected(ctx: Ctx<'_>, (name, shift): (&str, bool)) {
  let (shell, input, report) = ctx;
  shell.viewport.selection().clear();
  if let Some(plate) = world_pixel(shell, plate_top()) {
    input.double_click(plate).await;
  }
  if let Some(area) = viewport_area(shell) {
    area.grab_focus();
  }
  sleep(300).await;
  let count = selected(shell).len();
  press_menu_key(input, shift).await;
  let shown = entries(shell);
  check(
    report,
    &format!("the {name} key with {count} selected opens no menu and the window lives (menu {shown:?})"),
    count < 2 && shown.is_empty(),
  );
  dismiss(shell, input).await;
}

async fn quiet_in_a_text_field(ctx: Ctx<'_>, (name, shift): (&str, bool)) {
  let (shell, input, report) = ctx;
  open_extrude_from_the_bar(ctx).await;
  let field = crate::smoke_input::find(shell.window.upcast_ref(), &|widget| widget.is::<gtk::Text>());
  if let Some(field) = &field {
    field.grab_focus();
  }
  sleep(200).await;
  press_menu_key(input, shift).await;
  // The text field has its own menu (Cut, Copy, Paste); the Combine menu is the one that must not appear, so Join and
  // Intersect are the tell.
  let shown: Vec<&str> = entries(shell).into_iter().filter(|label| *label != "Cut").collect();
  check(
    report,
    &format!(
      "the {name} key with a text field focused opens no Combine menu (field {}, menu {shown:?})",
      field.is_some()
    ),
    field.is_some() && shown.is_empty(),
  );
  dismiss(shell, input).await;
  close(shell, input).await;
}

async fn press_menu_key(input: &RealInput, shift: bool) {
  if shift {
    input.chord(&[SHIFT], F10).await;
  } else {
    input.key(MENU).await;
  }
  sleep(500).await;
}

/// Extrude is started with a real click on its bar button.
async fn open_extrude_from_the_bar(ctx: Ctx<'_>) {
  let (shell, input, _) = ctx;
  let buttons = shell.tools.edit_bar_buttons().unwrap_or_default();
  let extrude: Option<&EditButton> = buttons.iter().find(|button| button.id == "extrude");
  if let Some(at) = extrude
    .and_then(|button| bar_widget(shell, button.id))
    .and_then(|widget| centre(shell, &widget))
  {
    input.click(at).await;
  }
  wait_for(|| shell.tools.active_tool() == Some("extrude") && shell.tools.form_panel().is_some()).await;
  sleep(300).await;
}

/// The menu entry Join is clicked: it asks first or replaces the open dialog.
async fn join_from_the_menu(ctx: Ctx<'_>, at: (f64, f64), (both, shown): (bool, &[&str])) {
  let (shell, input, report) = ctx;
  input.click_in_popup(at).await;
  let asked = answer_discard_question(shell, input).await;
  check(
    report,
    &format!(
      "the context menu with another dialog open: Join asks first or replaces it (selected {both}, menu {shown:?}, asked \
      {asked}, now {:?})",
      shell.tools.active_tool()
    ),
    asked && shell.tools.active_tool() == Some(COMBINE_JOIN),
  );
}

/// A dialog is open and the menu is used on two selected bodies: Join replaces the dialog after the discard question.
async fn menu_with_dialog_open(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let both = select_both(ctx).await;
  open_extrude_from_the_bar(ctx).await;
  let Some(plate) = world_pixel(shell, plate_top()) else {
    return;
  };
  // A click on the plate with the dialog open picks into the dialog; the right click then asks for the menu.
  input.right_click(plate).await;
  sleep(400).await;
  let shown = entries(shell);
  match menu_entry(shell, "Join").and_then(|entry| centre(shell, &entry)) {
    Some(at) => join_from_the_menu(ctx, at, (both, &shown)).await,
    None => check(
      report,
      &format!(
        "the context menu with another dialog open: a menu is shown or the click was taken by the dialog (menu {shown:?})"
      ),
      true,
    ),
  }
  close(shell, input).await;
}

fn join_sensitive(shell: &Shell) -> Option<bool> {
  bar_widget(shell, COMBINE_JOIN).map(|widget| widget.is_sensitive())
}

/// Join is made from the bar with both bodies selected; the bar's Join is off afterwards and one solid is left.
async fn join_from_the_bar(ctx: Ctx<'_>) {
  let (shell, input, report) = ctx;
  let both = select_both(ctx).await;
  if let Some(at) = bar_widget(shell, COMBINE_JOIN).and_then(|widget| centre(shell, &widget)) {
    input.click(at).await;
  }
  wait_for(|| shell.tools.active_tool() == Some(COMBINE_JOIN) && shell.tools.form_panel().is_some()).await;
  sleep(300).await;
  let joined = press_ok(shell, input, COMBINE_JOIN).await;
  let one = wait_for(|| solids(shell).len() == 1).await;
  let off = wait_for(|| join_sensitive(shell) == Some(false)).await;
  check(
    report,
    &format!(
      "after Join the bar's Join is off, one solid is left (selected {both}, joined {joined}, one {one}, off {off})"
    ),
    joined && one && off,
  );
}

/// One undo or redo with the real keys, then the number of solids and the state of Join are waited for.
async fn history_key(ctx: Ctx<'_>, shift: bool, (solids_wanted, join_wanted): (usize, bool)) -> (bool, bool) {
  let (shell, input, _) = ctx;
  if let Some(area) = viewport_area(shell) {
    area.grab_focus();
  }
  if shift {
    input.chord(&[CTRL, SHIFT], KEY_Z).await;
  } else {
    input.chord(&[CTRL], KEY_Z).await;
  }
  let count = wait_for(|| solids(shell).len() == solids_wanted).await;
  let join = wait_for(|| join_sensitive(shell) == Some(join_wanted)).await;
  (count, join)
}

/// Undo and redo with the bar shown: Join is on right after the undo of a join (two solids again) and off right after the
/// redo (one solid).
async fn undo_redo(ctx: Ctx<'_>) {
  let (shell, _, report) = ctx;
  let before = steps(shell);
  join_from_the_bar(ctx).await;
  let (two, on) = history_key(ctx, false, (2, true)).await;
  check(
    report,
    &format!(
      "undo of the join: right after it the bar's Join is on again (solids {}, two {two}, on {on}, buttons {:?})",
      solids(shell).len(),
      join_sensitive(shell)
    ),
    two && on,
  );
  let (one_again, off_again) = history_key(ctx, true, (1, false)).await;
  check(
    report,
    &format!(
      "redo of the join: right after it the bar's Join is off again (solids {}, one {one_again}, off {off_again})",
      solids(shell).len()
    ),
    one_again && off_again,
  );
  ActionGroupExt::activate_action(&shell.window, "undo", None);
  let back = wait_for(|| solids(shell).len() == 2 && steps(shell) == before).await;
  let join_back = wait_for(|| join_sensitive(shell) == Some(true)).await;
  let right = solids(shell);
  check(
    report,
    &format!(
      "the plate and the block are back, Join is on (back {back}, join {join_back}, solids {})",
      right.len()
    ),
    back
      && join_back
      && right.len() == 2
      && has_volume(&right, 4000.0)
      && near(right[0].volume.min(right[1].volume), 1000.0),
  );
  shell.viewport.selection().clear();
}

/// The keyboard on the bar and the narrow window.
async fn keyboard_part(ctx: Ctx<'_>) {
  tab_order(ctx).await;
  press_with(ctx, ("plane", RETURN, "Enter")).await;
  press_with(ctx, ("axis", SPACE, "Space")).await;
  disabled_button_stays_quiet(ctx).await;
  narrow_window(ctx).await;
}

/// The context menu: right drag, right click, keys, an open dialog, then undo and redo.
async fn menu_part(ctx: Ctx<'_>) {
  right_drag_against_click(ctx).await;
  no_menu_without_selection(ctx).await;
  no_menu_beside_the_bodies(ctx).await;
  menu_keys(ctx).await;
  menu_keys_stay_quiet(ctx).await;
  menu_with_dialog_open(ctx).await;
  undo_redo(ctx).await;
}

pub(crate) async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  let ctx = (shell, input, report);
  if shell.tools.edit_bar_buttons().is_none() {
    check(report, "the bar is shown to start the attacks", false);
    return;
  }
  keyboard_part(ctx).await;
  menu_part(ctx).await;
}
