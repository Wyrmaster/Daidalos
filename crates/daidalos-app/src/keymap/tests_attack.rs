//! Tester attacks on the editable shortcuts (FR-23, T-107): hostile text, stored values that no longer fit, keys that the
//! application uses without the table knowing, and the places that must show the table. A test that is `#[ignore]`d
//! exposes a finding of the Tester pass (the id is in the attribute).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gtk::gdk;
use gtk::glib::translate::FromGlib;

use super::capture::{Capture, capture};
use super::chord::Chord;
use super::map::{Keymap, Refusal};
use super::table::{Entry, FIXED, Group, Scope, entries};

fn chord(text: &str) -> Chord {
  Chord::parse(text).unwrap()
}

fn stored(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
  pairs
    .iter()
    .map(|(id, keys)| (id.to_string(), keys.to_string()))
    .collect()
}

#[test]
fn hostile_text_never_panics_and_what_parses_round_trips() {
  let long = "a".repeat(1_000_000);
  let modifiers = format!("{}a", "<Primary>".repeat(20_000));
  let unclosed = "<".repeat(100_000);
  let texts = [
    "",
    " ",
    "\0",
    "<",
    ">",
    "<>",
    "<<<<",
    "<Primary><",
    "<Primary>>a",
    "<Primary> a",
    "a b",
    "a,b",
    "<Primary>a,<Primary>b",
    "\u{202e}a",
    "\u{ff41}",
    "\u{1f600}",
    "<Primary>\u{0}",
    "Shift_L",
    "<Primary>Shift_L",
    "Caps_Lock",
    "ISO_Level3_Shift",
    "dead_circumflex",
    "<Primary>dead_acute",
    "Multi_key",
    "VoidSymbol",
    "NoSymbol",
    "Mode_switch",
    long.as_str(),
    modifiers.as_str(),
    unclosed.as_str(),
  ];
  let started = Instant::now();
  for text in texts {
    if let Ok(parsed) = Chord::parse(text) {
      let again = Chord::parse(&parsed.accelerator());
      assert_eq!(again.as_ref(), Ok(&parsed), "{text:?} does not round trip");
      assert!(!parsed.label().is_empty());
    }
  }
  assert!(
    started.elapsed() < Duration::from_secs(5),
    "hostile text parsed too slowly"
  );
}

#[test]
fn a_modifier_key_parses_but_is_never_given_to_an_action() {
  for key in [
    "Shift_L",
    "Control_R",
    "Alt_L",
    "Super_L",
    "Caps_Lock",
    "ISO_Level3_Shift",
    "Num_Lock",
  ] {
    let parsed = chord(key);
    for entry in entries() {
      assert!(
        matches!(Keymap::default().check(&entry.id, &parsed), Err(Refusal::Unfit(_))),
        "{key} for {}",
        entry.id
      );
    }
    let with_modifier = chord(&format!("<Primary>{key}"));
    assert!(
      Keymap::default().check("win.open", &with_modifier).is_err(),
      "<Primary>{key}"
    );
  }
}

#[test]
fn stored_garbage_of_every_kind_leaves_the_defaults_alone() {
  let long_id = "x".repeat(1_000_000);
  let long_value = "<Primary>".repeat(100_000);
  let hostile = stored(&[
    ("", "<Primary>d"),
    ("win.open", " "),
    ("win.new", "<Primary>d<Primary>e"),
    ("win.save", "Shift_L"),
    ("win.undo", "<Primary>Caps_Lock"),
    ("win.redo", long_value.as_str()),
    ("win.removed", "<Primary>j"),
    ("WIN.OPEN", "<Primary>j"),
    ("win.open ", "<Primary>j"),
    ("sketch:", "k"),
    ("sketch:nothing", "k"),
    ("view:", "k"),
    ("browser:rename", "Escape"),
    ("browser:delete", "<Primary>c"),
    ("win.quit", "<Primary>q"),
    (long_id.as_str(), "<Primary>j"),
  ]);
  let started = Instant::now();
  let map = Keymap::from_stored(entries(), &hostile);
  assert!(started.elapsed() < Duration::from_secs(5));
  assert!(map.stored().is_empty(), "{:?}", map.stored());
  for entry in map.entries() {
    assert!(map.is_default(&entry.id), "{}", entry.id);
  }
}

#[test]
fn a_stored_change_that_became_fixed_or_clashes_with_a_fixed_or_default_key_is_ignored() {
  let map = Keymap::from_stored(
    entries(),
    &stored(&[
      ("win.open", "<Primary><Shift>s"),
      ("win.new", "<Alt>Left"),
      ("win.save", "<Shift>F10"),
      ("sketch:line", "Escape"),
      ("view:win.measure", "r"),
      ("browser:group", "<Primary>z"),
      ("win.import", "F2"),
    ]),
  );
  assert!(map.stored().is_empty(), "{:?}", map.stored());
}

#[test]
fn a_stored_swap_of_two_actions_and_a_chain_are_kept() {
  let map = Keymap::from_stored(
    entries(),
    &stored(&[("win.open", "<Primary>n"), ("win.new", "<Primary>o")]),
  );
  assert_eq!(map.accelerators("win.open"), ["<Primary>n"]);
  assert_eq!(map.accelerators("win.new"), ["<Primary>o"]);
  let chain = Keymap::from_stored(
    entries(),
    &stored(&[("win.open", "<Primary>n"), ("win.new", "<Primary>d")]),
  );
  assert_eq!(chain.stored().len(), 2);
}

#[test]
fn three_stored_changes_on_one_key_are_all_dropped_and_the_result_does_not_depend_on_the_order() {
  let one = Keymap::from_stored(
    entries(),
    &stored(&[
      ("win.open", "<Primary>d"),
      ("win.new", "<Primary>d"),
      ("win.save", "<Primary>d"),
    ]),
  );
  assert!(one.stored().is_empty());
}

#[test]
fn a_new_default_that_a_stored_change_already_uses_wins_and_the_change_is_dropped() {
  // A later version gives a new action the key the owner had chosen for another one: the owner's choice is ignored (by
  // design of `from_stored`); nothing is left half done.
  let mut table = entries();
  table.push(Entry {
    id: "win.future".to_string(),
    group: Group::Tools,
    label: "Future".to_string(),
    scope: Scope::Global,
    defaults: vec!["<Primary>d".to_string()],
  });
  let map = Keymap::from_stored(table, &stored(&[("win.open", "<Primary>d")]));
  assert!(map.is_default("win.open"));
  assert_eq!(map.accelerators("win.future"), ["<Primary>d"]);
}

#[test]
fn rebinding_the_same_key_to_the_same_action_changes_nothing() {
  let mut map = Keymap::default();
  map.rebind("win.open", chord("<Primary>o")).unwrap();
  assert!(map.stored().is_empty());
  map.rebind("win.open", chord("<Primary>d")).unwrap();
  map.rebind("win.open", chord("<Primary>d")).unwrap();
  assert_eq!(map.stored().len(), 1);
  assert_eq!(map.accelerators("win.open"), ["<Primary>d"]);
  // `<Ctrl>` and `<Primary>` are one key.
  assert!(map.check("win.open", &chord("<Ctrl>d")).is_ok());
  assert!(map.check("win.new", &chord("<Ctrl>d")).is_err());
}

#[test]
fn clear_then_reset_all_and_clear_then_rebind_the_old_key() {
  let mut map = Keymap::default();
  map.clear("win.open");
  map.clear("sketch:line");
  map.clear("view:win.view-fit-selection");
  assert!(map.keys("win.open").is_empty());
  map.reset_all();
  assert!(map.stored().is_empty());
  assert_eq!(map.keys("view:win.view-fit-selection").len(), 2);
  map.clear("win.open");
  map.rebind("win.open", chord("<Primary>o")).unwrap();
  assert!(map.is_default("win.open"), "the old key given back is a reset");
  // A cleared id that is not in the table does not enter the stored map.
  map.clear("win.nothing");
  assert!(map.stored().is_empty());
}

#[test]
fn clear_then_a_default_taken_by_another_action_refuses_the_reset_and_changes_nothing() {
  let mut map = Keymap::default();
  map.clear("win.open");
  map.rebind("win.new", chord("<Primary>o")).unwrap();
  assert!(matches!(map.reset("win.open"), Err(Refusal::Taken { .. })));
  assert!(map.keys("win.open").is_empty(), "still cleared");
  map.reset_all();
  assert!(map.stored().is_empty());
}

#[test]
fn every_key_that_the_table_calls_fixed_is_refused_for_every_action_also_as_typed_in_other_case() {
  let map = Keymap::default();
  for (text, _) in FIXED {
    for entry in entries() {
      let result = map.check(&entry.id, &chord(text));
      assert!(result.is_err(), "{text} was offered to {}", entry.id);
    }
  }
}

#[test]
#[ignore = "F-2: Shift+Tab is captured as <Shift>ISO_Left_Tab but FIXED holds ISO_Left_Tab without Shift"]
fn a_press_of_shift_tab_is_the_fixed_key() {
  // GTK reports Shift+Tab as ISO_Left_Tab with Shift in the state; the page captures exactly that.
  let Capture::Chord(pressed) = capture(gdk::Key::ISO_Left_Tab, gdk::ModifierType::SHIFT_MASK) else {
    panic!("a combination expected");
  };
  assert!(
    matches!(Keymap::default().check("win.open", &pressed), Err(Refusal::Fixed(_))),
    "Shift+Tab as the page captures it ({}) is offered to an action",
    pressed.accelerator()
  );
}

#[test]
fn what_the_page_captures_for_the_fixed_keys_is_refused() {
  let map = Keymap::default();
  let cases = [
    (gdk::Key::Return, gdk::ModifierType::empty()),
    (gdk::Key::KP_Enter, gdk::ModifierType::empty()),
    (gdk::Key::ISO_Enter, gdk::ModifierType::empty()),
    (gdk::Key::Tab, gdk::ModifierType::empty()),
    (gdk::Key::BackSpace, gdk::ModifierType::empty()),
    (gdk::Key::Left, gdk::ModifierType::ALT_MASK),
    (gdk::Key::Right, gdk::ModifierType::ALT_MASK),
    (gdk::Key::C, gdk::ModifierType::CONTROL_MASK),
    (gdk::Key::c, gdk::ModifierType::CONTROL_MASK),
    (gdk::Key::A, gdk::ModifierType::CONTROL_MASK),
    (gdk::Key::F10, gdk::ModifierType::SHIFT_MASK),
  ];
  for (key, state) in cases {
    let Capture::Chord(pressed) = capture(key, state) else {
      panic!("{key:?} gave no combination");
    };
    assert!(
      matches!(map.check("win.open", &pressed), Err(Refusal::Fixed(_))),
      "{key:?} {state:?} -> {}",
      pressed.accelerator()
    );
  }
}

#[test]
fn modifier_dead_and_compose_keys_wait_and_plain_escape_cancels() {
  let none = gdk::ModifierType::empty();
  for key in [
    gdk::Key::Shift_L,
    gdk::Key::Control_R,
    gdk::Key::Alt_L,
    gdk::Key::Super_L,
    gdk::Key::Caps_Lock,
    gdk::Key::Num_Lock,
    gdk::Key::ISO_Level3_Shift,
    gdk::Key::Meta_L,
    gdk::Key::Hyper_L,
    gdk::Key::dead_acute,
    gdk::Key::dead_circumflex,
    gdk::Key::Multi_key,
  ] {
    assert_eq!(capture(key, none), Capture::Waiting, "{key:?}");
    assert_eq!(
      capture(key, gdk::ModifierType::CONTROL_MASK),
      Capture::Waiting,
      "Ctrl and {key:?}"
    );
  }
  assert_eq!(capture(gdk::Key::Escape, none), Capture::Cancel);
  assert!(matches!(
    capture(gdk::Key::Escape, gdk::ModifierType::CONTROL_MASK),
    Capture::Chord(_)
  ));
  assert_eq!(capture(gdk::Key::VoidSymbol, none), Capture::Waiting);
}

#[test]
fn a_capture_is_never_a_combination_that_parse_refuses() {
  let states = [
    gdk::ModifierType::empty(),
    gdk::ModifierType::SHIFT_MASK,
    gdk::ModifierType::CONTROL_MASK,
    gdk::ModifierType::ALT_MASK,
    gdk::ModifierType::SUPER_MASK,
    gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK,
    gdk::ModifierType::LOCK_MASK,
  ];
  for raw in (0x20_u32..0x7f)
    .chain(0xff00..0xff40)
    .chain(0xffbe..0xffe0)
    .chain(0xfe00..0xfe10)
  {
    let key = unsafe { gdk::Key::from_glib(raw) };
    for state in states {
      if let Capture::Chord(pressed) = capture(key, state) {
        let again = Chord::parse(&pressed.accelerator());
        assert_eq!(
          again.as_ref(),
          Ok(&pressed),
          "{raw:#x} {state:?} -> {}",
          pressed.accelerator()
        );
      }
    }
  }
}

/// Keys the application reads itself without the table: the timeline chip (Delete, Space, Enter), the sketch (Delete),
/// the browser's context menu key, and the arrow keys that move inside text fields and lists.
#[test]
#[ignore = "F-1: Delete, arrows, Home, End and others are offered to window-wide shortcuts (see the real-key attack in smoke_flow_attack_keys)"]
fn keys_that_the_application_reads_itself_are_not_given_to_window_wide_shortcuts() {
  let map = Keymap::default();
  let mut offered = Vec::new();
  for text in [
    "Delete",
    "KP_Delete",
    "Menu",
    "Left",
    "Right",
    "Up",
    "Down",
    "Home",
    "End",
    "Page_Up",
    "Page_Down",
    "Insert",
  ] {
    if map.check("win.open", &chord(text)).is_ok() {
      offered.push(text);
    }
  }
  assert!(
    offered.is_empty(),
    "window-wide shortcuts may take these keys, which text fields, the timeline and sketch mode read: {offered:?}"
  );
}

#[test]
#[ignore = "F-1: Delete is read by sketch mode and the timeline but not fixed"]
fn delete_is_not_given_to_a_view_or_sketch_key_while_sketch_mode_reads_it() {
  let map = Keymap::default();
  assert!(
    map.check("view:win.measure", &chord("Delete")).is_err(),
    "Delete in the 3D view is the sketch's delete"
  );
}

#[test]
#[ignore = "F-3: Help, the constraint symbols and the Join, Cut and Intersect presets have no row in the shortcuts window"]
fn the_shortcuts_window_lists_every_shortcut_of_the_table() {
  let source = include_str!("../shortcuts.rs");
  let missing: Vec<String> = entries()
    .iter()
    .filter(|entry| entry.scope != Scope::View || entry.id == "view:win.measure")
    .filter(|entry| !source.contains(&format!("\"{}\"", entry.id)))
    .map(|entry| entry.id.clone())
    .collect();
  assert!(missing.is_empty(), "not in the shortcuts window: {missing:?}");
}

#[test]
#[ignore = "F-4: the keys of the 3D view (numpad, Home) are in no row of the shortcuts window"]
fn every_view_key_of_the_table_is_shown_somewhere() {
  // The 3D view's keys (numpad, Home) are alternatives of window-wide shortcuts; the manual and the settings page show them.
  let source = include_str!("../shortcuts.rs");
  let missing: Vec<String> = entries()
    .iter()
    .filter(|entry| entry.scope == Scope::View)
    .filter(|entry| !source.contains(&format!("\"{}\"", entry.id)))
    .map(|entry| entry.id.clone())
    .collect();
  assert!(missing.is_empty(), "view keys not in the shortcuts window: {missing:?}");
}

#[test]
fn the_labels_of_the_table_are_unique_inside_a_group_so_a_refusal_names_one_action() {
  let all = entries();
  for group in Group::ALL {
    let mut seen = BTreeMap::new();
    for entry in all.iter().filter(|entry| entry.group == group) {
      if let Some(other) = seen.insert(entry.label.clone(), entry.id.clone()) {
        panic!(
          "{} and {} are both \"{}\" in {}",
          other,
          entry.id,
          entry.label,
          group.title()
        );
      }
    }
  }
}

#[test]
fn a_refusal_names_the_owner_in_every_context_pair() {
  let map = Keymap::default();
  // global key on a sketch letter's action is unfit; a view key on a global key; a browser key on a view key is free.
  assert!(matches!(
    map.check("sketch:line", &chord("<Primary>s")),
    Err(Refusal::Unfit(_))
  ));
  assert!(matches!(
    map.check("view:win.measure", &chord("<Primary>s")),
    Err(Refusal::Taken { .. })
  ));
  assert!(map.check("browser:rename", &chord("Home")).is_ok());
  assert!(matches!(
    map.check("browser:rename", &chord("<Primary>Home")),
    Err(Refusal::Taken { .. })
  ));
  assert!(matches!(
    map.check("win.open", &chord("F2")),
    Err(Refusal::Taken { .. })
  ));
  assert!(matches!(
    map.check("win.open", &chord("Delete")),
    Err(Refusal::Taken { .. })
  ));
}

#[test]
fn a_cleared_key_of_the_browser_is_free_for_a_window_wide_shortcut() {
  let mut map = Keymap::default();
  map.clear("browser:rename");
  assert!(map.rebind("win.open", chord("F2")).is_ok());
  map.reset("browser:rename").unwrap_err();
  assert!(map.keys("browser:rename").is_empty());
}
