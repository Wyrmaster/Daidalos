//! Tests of the table and the clash rules (FR-23, T-103, T-104).

use std::collections::{BTreeMap, BTreeSet};

use super::chord::Chord;
use super::map::{Keymap, Refusal};
use super::table::{FIXED, Scope, entries};

fn chord(text: &str) -> Chord {
  Chord::parse(text).unwrap()
}

fn taken_by(result: Result<(), Refusal>) -> String {
  match result {
    Err(Refusal::Taken { label, .. }) => label,
    other => panic!("expected a clash, got {other:?}"),
  }
}

#[test]
fn every_shortcut_has_a_unique_id_and_parsable_defaults() {
  let all = entries();
  let ids: BTreeSet<&str> = all.iter().map(|entry| entry.id.as_str()).collect();
  assert_eq!(ids.len(), all.len(), "an id is used twice");
  for entry in &all {
    assert!(!entry.label.is_empty(), "{}", entry.id);
    for key in &entry.defaults {
      assert!(Chord::parse(key).is_ok(), "{}: {key}", entry.id);
    }
  }
}

#[test]
fn the_table_has_every_group_and_every_tool_of_the_registry() {
  let all = entries();
  for tool in crate::tools::builtin::registry().defs() {
    let id = format!("win.{}", crate::tools::ui::action_name(tool.id));
    let entry = all.iter().find(|entry| entry.id == id).expect(&id);
    assert_eq!(entry.defaults.first().map(String::as_str), tool.accel, "{id}");
  }
  for group in super::table::Group::ALL {
    assert!(all.iter().any(|entry| entry.group == group), "{group:?}");
  }
  assert_eq!(all.iter().filter(|entry| entry.scope == Scope::Sketch).count(), 16);
  assert_eq!(all.iter().filter(|entry| entry.scope == Scope::Browser).count(), 3);
}

#[test]
fn the_defaults_clash_with_nothing() {
  let map = Keymap::default();
  for entry in map.entries() {
    for key in map.keys(&entry.id) {
      let others: Vec<&str> = map
        .entries()
        .iter()
        .filter(|other| other.id != entry.id && entry.scope.clashes_with(other.scope))
        .filter(|other| map.keys(&other.id).contains(&key))
        .map(|other| other.id.as_str())
        .collect();
      assert!(others.is_empty(), "{} and {others:?} share {key}", entry.id);
    }
  }
}

#[test]
fn the_defaults_fit_their_place_and_are_not_fixed() {
  let map = Keymap::default();
  let fixed: Vec<Chord> = FIXED.iter().map(|(text, _)| chord(text)).collect();
  for entry in map.entries() {
    for key in map.keys(&entry.id) {
      assert!(!fixed.contains(&key), "{} uses a fixed key {key}", entry.id);
      match entry.scope {
        Scope::Global | Scope::Browser => {
          assert!(!key.is_text_key() || key.has_command_modifier(), "{}: {key}", entry.id);
        }
        Scope::Sketch => assert!(key.is_plain_letter(), "{}: {key}", entry.id),
        Scope::Constraint => assert!(key.is_shift_letter(), "{}: {key}", entry.id),
        Scope::View => {}
      }
    }
  }
}

#[test]
fn the_fixed_keys_parse() {
  for (text, name) in FIXED {
    assert!(Chord::parse(text).is_ok(), "{text}");
    assert!(!name.is_empty());
  }
}

#[test]
fn a_global_key_clashes_with_every_scope_and_the_refusal_names_the_owner() {
  let map = Keymap::default();
  assert_eq!(taken_by(map.check("win.open", &chord("<Primary>s"))), "Save");
  assert_eq!(taken_by(map.check("view:win.measure", &chord("<Primary>m"))), "Measure");
  assert_eq!(taken_by(map.check("browser:delete", &chord("<Primary>z"))), "Undo");
  assert_eq!(taken_by(map.check("win.open", &chord("<Alt>1"))), "Front");
  let message = map
    .check("win.open", &chord("<Primary>s"))
    .unwrap_err()
    .message(&chord("<Primary>s"));
  assert!(
    message.contains("Ctrl+S") && message.contains("\"Save\"") && message.contains("Application"),
    "{message}"
  );
}

#[test]
fn sketch_letters_clash_with_the_keys_of_the_3d_view_but_not_with_the_browser() {
  let map = Keymap::default();
  assert_eq!(taken_by(map.check("sketch:line", &chord("m"))), "Measure");
  assert_eq!(taken_by(map.check("view:win.measure", &chord("l"))), "Line");
  assert_eq!(taken_by(map.check("sketch:line", &chord("r"))), "Rectangle");
  assert!(map.check("browser:rename", &chord("<Primary>l")).is_ok());
  assert!(
    map.check("view:win.measure", &chord("F2")).is_ok(),
    "the browser's F2 is another widget"
  );
  assert!(map.check("sketch:line", &chord("b")).is_ok());
}

#[test]
fn keys_of_the_same_scope_clash_and_the_own_key_does_not() {
  let map = Keymap::default();
  assert_eq!(
    taken_by(map.check("browser:delete", &chord("F2"))),
    "Rename the selected row"
  );
  assert!(map.check("browser:rename", &chord("F2")).is_ok());
  assert!(map.check("win.save", &chord("<Primary>s")).is_ok());
}

#[test]
fn fixed_keys_and_unfit_keys_are_refused() {
  let map = Keymap::default();
  for text in [
    "Escape",
    "Return",
    "KP_Enter",
    "Tab",
    "<Alt>Left",
    "<Alt>Right",
    "<Primary>c",
  ] {
    assert!(
      matches!(map.check("win.open", &chord(text)), Err(Refusal::Fixed(_))),
      "{text}"
    );
  }
  assert!(matches!(
    map.check("view:win.measure", &chord("Escape")),
    Err(Refusal::Fixed(_))
  ));
  assert!(
    matches!(map.check("win.open", &chord("q")), Err(Refusal::Unfit(_))),
    "a plain letter is typed into fields"
  );
  assert!(matches!(
    map.check("win.open", &chord("<Shift>q")),
    Err(Refusal::Unfit(_))
  ));
  assert!(matches!(map.check("win.open", &chord("5")), Err(Refusal::Unfit(_))));
  assert!(
    matches!(map.check("win.open", &chord("Shift_L")), Err(Refusal::Unfit(_))),
    "a modifier alone"
  );
  assert!(matches!(
    map.check("sketch:line", &chord("<Primary>l")),
    Err(Refusal::Unfit(_))
  ));
  assert!(matches!(map.check("sketch:line", &chord("5")), Err(Refusal::Unfit(_))));
  assert!(matches!(map.check("sketch:line", &chord("F5")), Err(Refusal::Unfit(_))));
  assert!(
    map.check("win.open", &chord("F5")).is_ok(),
    "a function key needs no modifier"
  );
  assert!(map.check("nothing", &chord("F5")).is_err());
}

#[test]
fn a_refused_change_changes_nothing() {
  let mut map = Keymap::default();
  assert!(map.rebind("win.open", chord("<Primary>s")).is_err());
  assert!(map.is_default("win.open") && map.is_default("win.save"));
  assert!(map.stored().is_empty());
}

#[test]
fn rebinding_frees_the_old_key_and_takes_the_new_one() {
  let mut map = Keymap::default();
  map.rebind("win.open", chord("<Primary>d")).unwrap();
  assert_eq!(map.accelerators("win.open"), vec!["<Primary>d".to_string()]);
  assert!(
    map.rebind("win.save", chord("<Primary>o")).is_ok(),
    "the old key of Open is free now"
  );
  assert_eq!(taken_by(map.check("win.new", &chord("<Primary>d"))), "Open");
  assert_eq!(map.stored().len(), 2);
}

#[test]
fn giving_the_default_back_is_a_reset() {
  let mut map = Keymap::default();
  map.rebind("win.open", chord("<Primary>d")).unwrap();
  map.rebind("win.open", chord("<Primary>o")).unwrap();
  assert!(map.is_default("win.open") && map.stored().is_empty());
}

#[test]
fn a_cleared_shortcut_has_no_key_and_is_stored_empty() {
  let mut map = Keymap::default();
  map.clear("win.open");
  assert!(map.keys("win.open").is_empty());
  assert_eq!(map.stored().get("win.open").map(String::as_str), Some(""));
  assert!(
    map.rebind("win.new", chord("<Primary>o")).is_ok(),
    "a cleared key is free"
  );
}

#[test]
fn reset_gives_the_defaults_back_unless_another_action_holds_a_default_key() {
  let mut map = Keymap::default();
  map.rebind("win.open", chord("<Primary>d")).unwrap();
  map.rebind("win.new", chord("<Primary>o")).unwrap();
  let refusal = map.reset("win.open").unwrap_err();
  assert!(
    matches!(&refusal, Refusal::Taken { label, .. } if label == "New"),
    "{refusal:?}"
  );
  assert!(!map.is_default("win.open"));
  map.reset("win.new").unwrap();
  map.reset("win.open").unwrap();
  assert!(map.stored().is_empty());
  map.rebind("win.open", chord("<Primary>d")).unwrap();
  map.rebind("sketch:line", chord("k")).unwrap();
  map.reset_all();
  assert!(map.stored().is_empty());
}

#[test]
fn a_two_key_default_is_replaced_by_one_key() {
  let mut map = Keymap::default();
  assert_eq!(map.keys("view:win.view-fit-selection").len(), 2);
  map
    .rebind("view:win.view-fit-selection", chord("<Primary>KP_9"))
    .unwrap();
  assert_eq!(map.keys("view:win.view-fit-selection"), vec![chord("<Primary>KP_9")]);
}

#[test]
fn stored_changes_come_back_and_stale_ones_are_ignored() {
  let stored: BTreeMap<String, String> = [
    ("win.open", "<Primary>d"),
    ("sketch:line", "k"),
    ("view:win.measure", ""),
    ("win.removed-long-ago", "<Primary>j"),
    ("win.save", "not a key <<"),
    ("win.new", "Escape"),
    ("win.export", "<Primary>z"),
    ("win.import", "q"),
  ]
  .into_iter()
  .map(|(id, keys)| (id.to_string(), keys.to_string()))
  .collect();
  let map = Keymap::from_stored(entries(), &stored);
  assert_eq!(map.accelerators("win.open"), vec!["<Primary>d".to_string()]);
  assert_eq!(map.accelerators("sketch:line"), vec!["k".to_string()]);
  assert!(map.keys("view:win.measure").is_empty());
  for kept_default in ["win.save", "win.new", "win.export", "win.import"] {
    assert!(map.is_default(kept_default), "{kept_default}");
  }
  assert!(map.keys("win.removed-long-ago").is_empty());
  assert_eq!(map.stored().len(), 3);
}

#[test]
fn stored_changes_round_trip() {
  let mut map = Keymap::default();
  map.rebind("win.open", chord("<Primary><Alt>d")).unwrap();
  map.rebind("sketch:circle", chord("k")).unwrap();
  map.clear("browser:group");
  let again = Keymap::from_stored(entries(), &map.stored());
  assert_eq!(again.stored(), map.stored());
  assert_eq!(again.accelerators("win.open"), map.accelerators("win.open"));
}

#[test]
fn two_stored_changes_on_one_key_are_both_dropped() {
  let stored: BTreeMap<String, String> = [("win.open", "<Primary>d"), ("win.new", "<Primary>d")]
    .into_iter()
    .map(|(id, keys)| (id.to_string(), keys.to_string()))
    .collect();
  let map = Keymap::from_stored(entries(), &stored);
  assert!(map.is_default("win.open") && map.is_default("win.new"));
}

#[test]
fn stored_garbage_and_dead_keys_are_ignored() {
  let stored: BTreeMap<String, String> = [
    ("win.open", "<Primary>nonsense"),
    ("win.new", "dead_acute"),
    ("win.save", "Multi_key"),
  ]
  .into_iter()
  .map(|(id, keys)| (id.to_string(), keys.to_string()))
  .collect();
  let map = Keymap::from_stored(entries(), &stored);
  for id in ["win.open", "win.new", "win.save"] {
    assert!(map.is_default(id), "{id}");
  }
}

#[test]
fn the_constraint_keys_are_in_the_table_with_the_old_defaults() {
  let map = Keymap::default();
  let defaults = [
    ("coincident", "<Shift>c"),
    ("horizontal", "<Shift>h"),
    ("vertical", "<Shift>v"),
    ("parallel", "<Shift>p"),
    ("perpendicular", "<Shift>n"),
    ("tangent", "<Shift>t"),
    ("equal", "<Shift>e"),
    ("concentric", "<Shift>o"),
    ("midpoint", "<Shift>m"),
    ("symmetric", "<Shift>s"),
    ("fix", "<Shift>f"),
  ];
  for (tool, keys) in defaults {
    assert_eq!(map.accelerators(&format!("constrain:{tool}")), [keys], "{tool}");
  }
}

#[test]
fn a_constraint_key_is_shift_and_a_letter_and_is_clash_checked() {
  let mut map = Keymap::default();
  let id = "constrain:coincident";
  assert!(matches!(map.check(id, &chord("c")), Err(Refusal::Unfit(_))));
  assert!(matches!(
    map.check(id, &chord("<Primary>c")),
    Err(Refusal::Fixed(_) | Refusal::Unfit(_))
  ));
  assert!(matches!(map.check(id, &chord("<Shift>F5")), Err(Refusal::Unfit(_))));
  let Err(Refusal::Taken { label, .. }) = map.check(id, &chord("<Shift>h")) else {
    panic!("Shift+H is the Horizontal constraint's");
  };
  assert_eq!(label, "Horizontal");
  map.rebind(id, chord("<Shift>k")).unwrap();
  assert_eq!(map.accelerators(id), ["<Shift>k"]);
  map.reset(id).unwrap();
  assert!(map.is_default(id));
  map.clear(id);
  assert!(map.keys(id).is_empty());
}

#[test]
fn a_sketch_letter_is_a_plain_letter_and_a_global_or_browser_key_never_a_shift_letter() {
  let map = Keymap::default();
  assert!(matches!(
    map.check("sketch:line", &chord("<Shift>c")),
    Err(Refusal::Unfit(_))
  ));
  assert!(matches!(
    map.check("win.open", &chord("<Shift>c")),
    Err(Refusal::Unfit(_))
  ));
  assert!(matches!(
    map.check("browser:rename", &chord("<Shift>c")),
    Err(Refusal::Unfit(_))
  ));
  assert!(matches!(
    map.check("view:win.measure", &chord("<Shift>c")),
    Err(Refusal::Taken { .. })
  ));
}

#[test]
fn f2_belongs_to_the_timeline_so_a_window_wide_shortcut_cannot_have_it_but_the_browser_keeps_it() {
  let map = Keymap::default();
  assert_eq!(map.accelerators("browser:rename"), ["F2"]);
  assert!(matches!(
    map.check("win.open", &chord("F2")),
    Err(Refusal::Taken { .. })
  ));
  let mut cleared = Keymap::default();
  cleared.clear("browser:rename");
  assert!(matches!(
    cleared.check("win.open", &chord("F2")),
    Err(Refusal::Fixed(name)) if name.contains("timeline")
  ));
  cleared.reset("browser:rename").unwrap();
  assert_eq!(cleared.accelerators("browser:rename"), ["F2"]);
}

#[test]
fn a_plain_k_pressed_for_a_constraint_is_unfit() {
  use super::capture::{Capture, capture};
  let Capture::Chord(pressed) = capture(gtk::gdk::Key::k, gtk::gdk::ModifierType::empty()) else {
    panic!("a combination expected");
  };
  let Err(Refusal::Unfit(why)) = Keymap::default().check("constrain:horizontal", &pressed) else {
    panic!("a plain letter is no constraint key");
  };
  assert!(why.contains("sketch constraints use Shift and one letter"), "{why}");
}
