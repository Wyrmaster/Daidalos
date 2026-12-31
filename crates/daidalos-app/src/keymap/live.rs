//! The keys in force while the application runs (FR-23): one `Keymap` per thread (the GTK main thread; the pure tests have
//! their own, with the defaults), and the places that must follow a change register here. The places that show a key
//! (tooltips, the shortcuts window, the sketch tips) ask for it here instead of keeping their own copy.

use std::cell::RefCell;
use std::rc::Rc;

use super::chord::Chord;
use super::map::Keymap;
use super::table::{CONSTRAIN_PREFIX, SKETCH_PREFIX};

thread_local! {
  static LIVE: RefCell<Keymap> = RefCell::new(Keymap::default());
  static WATCHERS: RefCell<Vec<Rc<dyn Fn() -> bool>>> = const { RefCell::new(Vec::new()) };
}

/// Reads the keys in force.
pub fn with<R>(read: impl FnOnce(&Keymap) -> R) -> R {
  LIVE.with_borrow(read)
}

/// Puts `keymap` in force and tells everybody who follows the keys.
pub fn set(keymap: Keymap) {
  LIVE.with_borrow_mut(|live| *live = keymap);
  let watchers: Vec<Rc<dyn Fn() -> bool>> = WATCHERS.with_borrow(Clone::clone);
  // A watcher whose widget is gone says so by returning false, and is dropped.
  let gone: Vec<_> = watchers.iter().filter(|watcher| !watcher()).collect();
  if !gone.is_empty() {
    WATCHERS.with_borrow_mut(|all| all.retain(|watcher| !gone.iter().any(|dead| Rc::ptr_eq(watcher, dead))));
  }
}

/// Calls `follow` after every change of the keys in force until it returns false (its widget is gone). It must hold the
/// widgets it touches weakly.
pub fn on_change(follow: impl Fn() -> bool + 'static) {
  WATCHERS.with_borrow_mut(|watchers| watchers.push(Rc::new(follow)));
}

/// The accelerator texts of `id` in force (`win.save`, `view:win.measure`, `sketch:line`, `browser:rename`).
pub fn accelerators(id: &str) -> Vec<String> {
  with(|keymap| keymap.accelerators(id))
}

/// The labels of the keys of `id` in force (`Ctrl+Shift+X`).
pub fn labels(id: &str) -> Vec<String> {
  with(|keymap| keymap.keys(id).iter().map(Chord::label).collect())
}

/// The tool a plain letter starts in sketch mode (`l` gives `line`), `None` when no tool has the letter.
pub fn sketch_tool_of(letter: char) -> Option<String> {
  let key = letter.to_ascii_lowercase().to_string();
  with(|keymap| {
    keymap
      .entries()
      .iter()
      .filter_map(|entry| entry.id.strip_prefix(SKETCH_PREFIX))
      .find(|tool| {
        keymap
          .keys(&format!("{SKETCH_PREFIX}{tool}"))
          .iter()
          .any(|chord| chord.is_plain_letter() && chord.key == key)
      })
      .map(str::to_string)
  })
}

/// The id of the constraint tool that Shift and `letter` start (`C` gives `coincident`), `None` for a letter nobody has or
/// one that is not typed with Shift.
pub fn constraint_tool_of(letter: char) -> Option<String> {
  if !letter.is_ascii_uppercase() {
    return None;
  }
  let key = letter.to_ascii_lowercase().to_string();
  with(|keymap| {
    keymap
      .entries()
      .iter()
      .filter_map(|entry| entry.id.strip_prefix(CONSTRAIN_PREFIX))
      .find(|tool| {
        keymap
          .keys(&format!("{CONSTRAIN_PREFIX}{tool}"))
          .iter()
          .any(|chord| chord.is_shift_letter() && chord.key == key)
      })
      .map(str::to_string)
  })
}

/// The letter of a sketch tool in force, upper case for a tip (`line` gives `L`); `None` when it has none.
pub fn sketch_letter_of(tool: &str) -> Option<char> {
  with(|keymap| {
    keymap
      .keys(&format!("{SKETCH_PREFIX}{tool}"))
      .first()
      .and_then(|chord| chord.key.chars().next())
      .map(|letter| letter.to_ascii_uppercase())
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_sketch_letters_follow_the_keys_in_force() {
    assert_eq!(sketch_tool_of('l').as_deref(), Some("line"));
    assert_eq!(sketch_tool_of('L').as_deref(), Some("line"));
    assert_eq!(sketch_letter_of("line"), Some('L'));
    let mut keymap = Keymap::default();
    keymap.rebind("sketch:line", Chord::parse("k").unwrap()).unwrap();
    set(keymap);
    assert_eq!(sketch_tool_of('k').as_deref(), Some("line"));
    assert_eq!(sketch_tool_of('l'), None);
    assert_eq!(sketch_letter_of("line"), Some('K'));
    set(Keymap::default());
  }

  #[test]
  fn the_constraint_keys_follow_the_keys_in_force() {
    assert_eq!(constraint_tool_of('C').as_deref(), Some("coincident"));
    assert_eq!(constraint_tool_of('c'), None);
    let mut keymap = Keymap::default();
    keymap
      .rebind("constrain:coincident", Chord::parse("<Shift>k").unwrap())
      .unwrap();
    set(keymap);
    assert_eq!(constraint_tool_of('K').as_deref(), Some("coincident"));
    assert_eq!(constraint_tool_of('C'), None);
    set(Keymap::default());
  }

  #[test]
  fn a_watcher_hears_a_new_map() {
    let heard = Rc::new(std::cell::Cell::new(0));
    let count = Rc::clone(&heard);
    on_change(move || {
      count.set(count.get() + 1);
      true
    });
    set(Keymap::default());
    assert_eq!(heard.get(), 1);
  }

  #[test]
  fn a_watcher_that_says_it_is_gone_is_dropped() {
    let heard = Rc::new(std::cell::Cell::new(0));
    let count = Rc::clone(&heard);
    on_change(move || {
      count.set(count.get() + 1);
      false
    });
    set(Keymap::default());
    set(Keymap::default());
    assert_eq!(heard.get(), 1);
  }
}
