//! A key press as a combination for the settings page (FR-23, T-105): the modifiers are read from the event state, a key
//! that only changes a modifier is ignored and plain Escape cancels.

use gtk::gdk;

use super::chord::Chord;

/// What a key press means while the page waits for a combination.
#[derive(Debug, PartialEq, Eq)]
pub enum Capture {
  /// Only a modifier is held down: keep waiting.
  Waiting,
  /// Plain Escape: stop waiting, change nothing.
  Cancel,
  /// A combination.
  Chord(Chord),
}

/// The combination of a press of `keyval` with the modifiers of `state`.
pub fn capture(keyval: gdk::Key, state: gdk::ModifierType) -> Capture {
  let Some(name) = keyval.to_lower().name() else {
    return Capture::Waiting;
  };
  if Chord::is_modifier_only(&name) {
    return Capture::Waiting;
  }
  if !Chord::is_usable_key(&name) {
    return Capture::Waiting;
  }
  let mut chord = Chord::new(&name);
  chord.ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
  chord.alt = state.contains(gdk::ModifierType::ALT_MASK);
  chord.logo = state.contains(gdk::ModifierType::SUPER_MASK);
  // Shift is part of a punctuation key (`?` is Shift+`/`), so only the keys without a character keep it.
  let character = keyval.to_unicode().is_some_and(|c| !c.is_alphabetic());
  chord.shift = state.contains(gdk::ModifierType::SHIFT_MASK) && !character;
  if chord.key == "Escape" && !chord.has_command_modifier() && !chord.shift {
    return Capture::Cancel;
  }
  Capture::Chord(chord)
}
