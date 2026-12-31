//! Tester attacks on the editable shortcuts with real keys (FR-23, AC-23.4, AC-23.5), run at the end of the part `flow`: a
//! window-wide shortcut that the table lets the owner give to an editing key (Left, Delete, Home) must not take the key from
//! the text field that has the focus, and a Join, Cut or Intersect preset bound to a key opens its dialog. The keys are put in
//! force through the keymap that the settings page feeds (`live::set`), then restored. Every check says what it saw.

use adw::prelude::*;

use crate::keymap::chord::Chord;
use crate::keymap::live;
use crate::keymap::map::Keymap;
use crate::smoke::{Report, sleep};
use crate::smoke_flow::{CTRL, ESCAPE};
use crate::smoke_flow_settings::open_settings;
use crate::smoke_input::RealInput;
use crate::smoke_panels::wait_for;
use crate::tools::builtin::COMBINE_JOIN;
use crate::tools::ui::action_name;
use crate::window::Shell;

const KEY_A: u32 = 0x61;
const KEY_J: u32 = 0x6a;
const ALT: u32 = 0xffe9;
const LEFT: u32 = 0xff51;
const HOME: u32 = 0xff50;
const DELETE: u32 = 0xffff;

const BROWSER: &str = "win.toggle-browser";

fn bind(id: &str, key: &str) -> Result<(), String> {
  let mut map = live::with(Clone::clone);
  // The owners of the key in the table are cleared first, so that the key is free for the shortcut under test.
  for owner in ["browser:delete", "view:win.view-fit", "browser:rename"] {
    map.clear(owner);
  }
  map
    .rebind(id, Chord::parse(key).map_err(|error| format!("{error:?}"))?)
    .map_err(|refusal| format!("{refusal:?}"))?;
  live::set(map);
  Ok(())
}

fn browser_visible(shell: &Shell) -> Option<bool> {
  shell
    .window
    .action_state("toggle-browser")
    .and_then(|state| state.get::<bool>())
}

/// The precision field of the settings window gets `12`, the key `press`, then the characters `after`: what the field says
/// and whether the browser toggled. The field is the focus of the window that opens.
async fn type_with(shell: &Shell, input: &RealInput, steps: (&[u32], u32, &str)) -> Option<(String, bool)> {
  let (before_keys, press, after) = steps;
  let dialog = open_settings(shell, input).await?;
  let browser = browser_visible(shell);
  input.chord(&[CTRL], KEY_A).await;
  let typed = [0x31_u32, 0x32].into_iter().chain(before_keys.iter().copied());
  let after = after.chars().map(u32::from);
  for key in typed.chain([press]).chain(after) {
    input.key(key).await;
  }
  sleep(200).await;
  let text = dialog.text();
  let toggled = browser_visible(shell) != browser;
  input.key(ESCAPE).await;
  wait_for(|| crate::settings_window::SettingsDialog::open().is_none() || shell.window.visible_dialog().is_none())
    .await;
  dialog.dismiss();
  Some((text, toggled))
}

/// Name, key text, keys typed before, the key pressed, characters typed after, the wanted field text.
type KeyCase = (
  &'static str,
  &'static str,
  &'static [u32],
  u32,
  &'static str,
  &'static str,
);

/// A window-wide shortcut on an editing key must leave the key to the text field.
async fn editing_keys_in_a_field(shell: &Shell, input: &RealInput, report: &Report) {
  let cases: [KeyCase; 3] = [
    ("Left", "Left", &[], LEFT, "3", "132"),
    ("Delete", "Delete", &[HOME], DELETE, "", "2"),
    ("Home", "Home", &[], HOME, "3", "312"),
  ];
  for (name, key, before, press, after, wanted) in cases {
    let offered = bind(BROWSER, key);
    let seen = type_with(shell, input, (before, press, after)).await;
    live::set(Keymap::default());
    sleep(200).await;
    let (text, toggled) = seen.clone().unwrap_or_default();
    report.borrow_mut().check(
      &format!(
        "attack: the Browser shortcut given to {name} ({offered:?}) leaves {name} to the text field that has the focus \
        (typed 12, then {name}: field {text:?}, wanted {wanted:?}, browser toggled instead: {toggled})"
      ),
      offered.is_err() || (seen.is_some() && text == wanted && !toggled),
    );
  }
}

/// A Join preset bound to Ctrl+Alt+J and pressed with real keys opens its dialog (when Combine can run).
async fn preset_on_a_key(shell: &Shell, input: &RealInput, report: &Report) {
  let id = format!("win.{}", action_name(COMBINE_JOIN));
  let bound = bind(&id, "<Primary><Alt>j");
  let enabled = shell
    .window
    .lookup_action(&action_name(COMBINE_JOIN))
    .and_then(|action| action.downcast::<gtk::gio::SimpleAction>().ok())
    .is_some_and(|action| action.is_enabled());
  sleep(200).await;
  let registered: Vec<String> = shell
    .window
    .application()
    .map(|app| app.accels_for_action(&id).iter().map(ToString::to_string).collect())
    .unwrap_or_default();
  input.chord(&[CTRL, ALT], KEY_J).await;
  let opened = wait_for(|| shell.tools.active_tool() == Some(COMBINE_JOIN)).await;
  input.key(ESCAPE).await;
  sleep(300).await;
  live::set(Keymap::default());
  report.borrow_mut().check(
    &format!(
      "attack: the Join preset given Ctrl+Alt+J ({bound:?}, registered {registered:?}, Combine enabled {enabled}) opens \
      its dialog with the real keys (opened {opened})"
    ),
    bound.is_ok() && (!enabled || opened),
  );
}

pub async fn run(shell: &Shell, input: &RealInput, report: &Report) {
  editing_keys_in_a_field(shell, input, report).await;
  preset_on_a_key(shell, input, report).await;
}
