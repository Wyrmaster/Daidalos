//! Editable shortcuts with real input (FR-23, T-106, AC-23.1 to AC-23.4): the shortcut page of the settings window is opened
//! with real clicks, a shortcut is given other keys by clicking its row and pressing them, the new keys work and the old
//! ones do not, a key that another action has is refused with that action's name, Escape stops waiting, and reset gives the
//! default back.

use std::rc::Rc;

use adw::prelude::*;

use crate::keymap::live;
use crate::settings_shortcuts::{PAGE_TITLE, ShortcutsPage};
use crate::settings_window::SettingsDialog;
use crate::smoke::{Report, sleep};
use crate::smoke_flow::{CTRL, ESCAPE};
use crate::smoke_flow_settings::open_settings;
use crate::smoke_input::{RealInput, centre, find};
use crate::smoke_panels::wait_for;
use crate::window::Shell;

/// X keysyms: Alt_L, the letters b and s, F9.
const ALT: u32 = 0xffe9;
const KEY_B: u32 = 0x62;
const KEY_S: u32 = 0x73;
const KEY_F9: u32 = 0xffc6;

const BROWSER: &str = "win.toggle-browser";
const PROPERTIES: &str = "win.toggle-properties";

/// The settings window with the shortcut page, reached with a real click on its row.
async fn open_page(shell: &Shell, input: &RealInput) -> Option<(Rc<SettingsDialog>, Rc<ShortcutsPage>)> {
  let dialog = open_settings(shell, input).await?;
  let row = find(shell.window.upcast_ref(), &|widget| {
    widget
      .downcast_ref::<adw::ActionRow>()
      .is_some_and(|row| row.title() == PAGE_TITLE)
  })?;
  row.grab_focus();
  sleep(400).await;
  input.click_in_popup(centre(shell, &row)?).await;
  wait_for(|| dialog.shortcuts_shown()).await;
  sleep(300).await;
  dialog.shortcuts_shown().then(|| {
    let page = dialog.open_shortcuts();
    (dialog, page)
  })
}

/// Opens the page, or records the failure under `what`.
pub(crate) async fn open_or_fail(
  shell: &Shell,
  input: &RealInput,
  report: &Report,
  what: &str,
) -> Option<(Rc<SettingsDialog>, Rc<ShortcutsPage>)> {
  let opened = open_page(shell, input).await;
  if opened.is_none() {
    report.borrow_mut().check(what, false);
  }
  opened
}

/// A real click on the key button of a shortcut: it waits for keys afterwards.
pub(crate) async fn click_key(shell: &Shell, input: &RealInput, page: &ShortcutsPage, id: &str) -> bool {
  let Some(button) = page.key_button(id) else {
    return false;
  };
  button.grab_focus();
  sleep(400).await;
  let Some(at) = centre(shell, button.upcast_ref()) else {
    return false;
  };
  input.click_in_popup(at).await;
  wait_for(|| page.waiting_id().as_deref() == Some(id)).await
}

pub(crate) fn all_true(checks: &[bool]) -> bool {
  checks.iter().all(|check| *check)
}

pub(crate) fn mentions(message: &Option<String>, name: &str) -> bool {
  message.as_deref().is_some_and(|text| text.contains(name))
}

fn browser_visible(shell: &Shell) -> Option<bool> {
  shell
    .window
    .action_state("toggle-browser")
    .and_then(|state| state.get::<bool>())
}

fn accelerators(shell: &Shell, action: &str) -> Vec<String> {
  shell
    .window
    .application()
    .map(|app| app.accels_for_action(action).iter().map(ToString::to_string).collect())
    .unwrap_or_default()
}

/// Presses the new keys, then F9: the browser state before, after the new keys and after F9.
async fn press_new_then_old(shell: &Shell, input: &RealInput) -> (Option<bool>, Option<bool>, Option<bool>) {
  let before = browser_visible(shell);
  input.chord(&[CTRL, ALT], KEY_B).await;
  sleep(300).await;
  let after_new = browser_visible(shell);
  input.key(KEY_F9).await;
  sleep(300).await;
  (before, after_new, browser_visible(shell))
}

/// Rebinds Browser to Ctrl+Alt+B with real keys, then uses the new keys and finds the old ones dead.
async fn rebind_and_use(shell: &Shell, input: &RealInput, report: &Report) {
  let Some((dialog, page)) = open_or_fail(
    shell,
    input,
    report,
    "flow: the shortcut page opens with a real click on its row in the Settings",
  )
  .await
  else {
    return;
  };
  let listed = page.row_count();
  let waiting = click_key(shell, input, &page, BROWSER).await;
  let shown_waiting = page.key_text(BROWSER);
  input.chord(&[CTRL, ALT], KEY_B).await;
  sleep(200).await;
  let text = page.key_text(BROWSER);
  let accels = accelerators(shell, BROWSER);
  dialog.dismiss();
  sleep(300).await;
  let (before, after_new, after_old) = press_new_then_old(shell, input).await;
  report.borrow_mut().check(
    &format!(
      "flow: a click on the Browser shortcut waits for keys ({shown_waiting:?}), Ctrl+Alt+B pressed with real keys is \
      shown as {text:?} among {listed} shortcuts and registered ({accels:?}); the new keys toggle the browser \
      ({before:?} -> {after_new:?}) and F9 does not any more (still {after_old:?})"
    ),
    all_true(&[
      listed > 60,
      waiting,
      shown_waiting.as_deref() == Some(crate::settings_shortcuts::WAITING_TEXT),
      text.as_deref() == Some("Ctrl+Alt+B"),
      accels == ["<Control><Alt>b"],
      before.is_some(),
      after_new == before.map(|visible| !visible),
      after_old == after_new,
    ]),
  );
  input.chord(&[CTRL, ALT], KEY_B).await;
  sleep(300).await;
}

/// The letter R on the Line shortcut: waiting, the refusal message and the keys Line has afterwards.
async fn refuse_letter(shell: &Shell, input: &RealInput, page: &ShortcutsPage) -> (bool, Option<String>, Vec<String>) {
  let waiting = click_key(shell, input, page, "sketch:line").await;
  input.key(0x72).await;
  sleep(200).await;
  (waiting, page.shown_message(), live::labels("sketch:line"))
}

/// A key another action has is refused with its name, nothing changes; Escape stops waiting.
async fn refuse_and_cancel(shell: &Shell, input: &RealInput, report: &Report) {
  let Some((dialog, page)) = open_or_fail(shell, input, report, "flow: the shortcut page opens again").await else {
    return;
  };
  let waiting = click_key(shell, input, &page, PROPERTIES).await;
  input.chord(&[CTRL], KEY_S).await;
  sleep(200).await;
  let message = page.shown_message();
  let kept = page.key_text(PROPERTIES);
  let stopped = page.waiting_id().is_none();
  let owner_kept = live::labels("win.save");
  let (sketch_waiting, sketch_message, line) = refuse_letter(shell, input, &page).await;
  let cancel_waiting = click_key(shell, input, &page, PROPERTIES).await;
  input.key(ESCAPE).await;
  sleep(200).await;
  let cancelled = page.waiting_id().is_none() && dialog.shortcuts_shown();
  report.borrow_mut().check(
    &format!(
      "flow: Ctrl+S on the Properties shortcut is refused with the name of its owner (message {message:?}, Properties \
      still {kept:?}, Save still {owner_kept:?}); the letter R on the Line shortcut is refused ({sketch_message:?}, \
      Line still {line:?}); Escape stops waiting and keeps the page open (cancelled: {cancelled})"
    ),
    all_true(&[
      waiting,
      mentions(&message, "\"Save\""),
      kept.as_deref() == Some("Shift+F9"),
      stopped,
      owner_kept == ["Ctrl+S"],
      sketch_waiting,
      mentions(&sketch_message, "\"Rectangle\""),
      line == ["L"],
      cancel_waiting,
      cancelled,
    ]),
  );
  dialog.dismiss();
}

/// Reset gives the default keys back, and they work again.
async fn reset_and_use(shell: &Shell, input: &RealInput, report: &Report) {
  let Some((dialog, page)) = open_or_fail(shell, input, report, "flow: the shortcut page opens a third time").await
  else {
    return;
  };
  let changed = page.key_text(BROWSER);
  let Some(button) = page.reset_button(BROWSER) else {
    return;
  };
  button.grab_focus();
  sleep(400).await;
  let Some(at) = centre(shell, button.upcast_ref()) else {
    return;
  };
  input.click_in_popup(at).await;
  sleep(200).await;
  let text = page.key_text(BROWSER);
  let accels = accelerators(shell, BROWSER);
  dialog.dismiss();
  sleep(300).await;
  let before = browser_visible(shell);
  input.key(KEY_F9).await;
  sleep(300).await;
  let after = browser_visible(shell);
  input.key(KEY_F9).await;
  sleep(300).await;
  report.borrow_mut().check(
    &format!(
      "flow: the reset button of the Browser shortcut gives F9 back ({changed:?} -> {text:?}, registered {accels:?}) and \
      F9 toggles the browser again ({before:?} -> {after:?})"
    ),
    changed.as_deref() == Some("Ctrl+Alt+B")
      && text.as_deref() == Some("F9")
      && accels == ["F9"]
      && after == before.map(|visible| !visible),
  );
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  rebind_and_use(shell, input, report).await;
  refuse_and_cancel(shell, input, report).await;
  reset_and_use(shell, input, report).await;
  crate::smoke_flow_constraint_keys::run(shell, input, report).await;
}
