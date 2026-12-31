//! The sketch constraint keys are editable with real input (FR-23, T-133): Shift+K is given to the Coincident constraint on
//! the settings page, a key that another constraint has is refused with its name (plain letters and Shift+letters for
//! the other places are unit tests of the keymap), the new keys start the constraint in
//! sketch mode and the old ones do not, and reset gives the default back.

use adw::prelude::*;

use crate::settings_shortcuts::ShortcutsPage;
use crate::smoke::{Report, sleep};
use crate::smoke_flow::{ESCAPE, press_button, settle_view, start_sketch};
use crate::smoke_flow_keys::{all_true, click_key, mentions, open_or_fail};
use crate::smoke_input::{RealInput, centre};
use crate::smoke_panels::wait_for;
use crate::window::Shell;

/// X keysyms: Shift_L, the letters k, c and h.
const SHIFT: u32 = 0xffe1;
const KEY_K: u32 = 0x6b;
const KEY_C: u32 = 0x63;
const KEY_H: u32 = 0x68;

const COINCIDENT: &str = "constrain:coincident";
const HORIZONTAL: &str = "constrain:horizontal";

/// The hint of the sketch tool while the constraint `name` waits for its picks.
fn constraint_hint(shell: &Shell, name: &str) -> bool {
  shell
    .tools
    .hint_shown()
    .is_some_and(|hint| hint.starts_with(&format!("{name}:")))
}

/// Shift and the letter with real keys, then Escape: whether the constraint `name` started.
async fn press_and_leave(shell: &Shell, input: &RealInput, letter: u32, name: &str) -> bool {
  input.chord(&[SHIFT], letter).await;
  sleep(300).await;
  let started = constraint_hint(shell, name);
  input.key(ESCAPE).await;
  sleep(300).await;
  started
}

/// Shift+K on Coincident, then on Horizontal: the key text of the first, and the refusal message and key of the second.
async fn press_on_two(
  shell: &Shell,
  input: &RealInput,
  page: &ShortcutsPage,
) -> (bool, Option<String>, Option<String>, Option<String>) {
  let waiting = click_key(shell, input, page, COINCIDENT).await;
  input.chord(&[SHIFT], KEY_K).await;
  sleep(200).await;
  let text = page.key_text(COINCIDENT);
  let refusing = click_key(shell, input, page, HORIZONTAL).await;
  input.chord(&[SHIFT], KEY_K).await;
  sleep(200).await;
  (
    waiting && refusing,
    text,
    page.shown_message(),
    page.key_text(HORIZONTAL),
  )
}

/// Shift+K on Coincident, Shift+K refused on Horizontal (Coincident has it), both through the page with real input.
async fn rebind_and_refuse(shell: &Shell, input: &RealInput, report: &Report) {
  let Some((dialog, page)) = open_or_fail(
    shell,
    input,
    report,
    "flow: the shortcut page opens for the constraints",
  )
  .await
  else {
    return;
  };
  let (waited, text, message, kept) = press_on_two(shell, input, &page).await;
  dialog.dismiss();
  sleep(300).await;
  report.borrow_mut().check(
    &format!(
      "flow: Shift+K pressed with real keys on the Coincident constraint is shown as {text:?}; the same keys on Horizontal \
      are refused with the name of the owner ({message:?}, Horizontal still {kept:?})"
    ),
    all_true(&[
      waited,
      text.as_deref() == Some("Shift+K"),
      mentions(&message, "\"Coincident\""),
      kept.as_deref() == Some("Shift+H"),
    ]),
  );
}

/// In sketch mode Shift+K starts Coincident and Shift+C does nothing; Horizontal keeps Shift+H.
async fn use_in_sketch(shell: &Shell, input: &RealInput, report: &Report) {
  let started = start_sketch(shell).await && settle_view(shell).await;
  let new_keys = press_and_leave(shell, input, KEY_K, "Coincident").await;
  let old_keys = press_and_leave(shell, input, KEY_C, "Coincident").await;
  let other = press_and_leave(shell, input, KEY_H, "Horizontal").await;
  press_button(shell, input, "Finish Sketch").await;
  wait_for(|| shell.tools.active_tool().is_none()).await;
  report.borrow_mut().check(
    &format!(
      "flow: in sketch mode Shift+K starts the Coincident constraint ({new_keys}), Shift+C does not any more \
      ({old_keys}) and Shift+H still starts Horizontal ({other})"
    ),
    started && new_keys && !old_keys && other,
  );
}

/// Reset gives Shift+C back.
async fn reset_default(shell: &Shell, input: &RealInput, report: &Report) {
  let Some((dialog, page)) = open_or_fail(
    shell,
    input,
    report,
    "flow: the shortcut page opens to reset the constraint",
  )
  .await
  else {
    return;
  };
  let changed = page.key_text(COINCIDENT);
  let Some(button) = page.reset_button(COINCIDENT) else {
    return;
  };
  button.grab_focus();
  sleep(400).await;
  let Some(at) = centre(shell, button.upcast_ref()) else {
    return;
  };
  input.click_in_popup(at).await;
  sleep(200).await;
  let text = page.key_text(COINCIDENT);
  dialog.dismiss();
  report.borrow_mut().check(
    &format!("flow: the reset button of the Coincident constraint gives Shift+C back ({changed:?} -> {text:?})"),
    changed.as_deref() == Some("Shift+K") && text.as_deref() == Some("Shift+C"),
  );
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  rebind_and_refuse(shell, input, report).await;
  use_in_sketch(shell, input, report).await;
  reset_default(shell, input, report).await;
}
