//! One key combination without GTK: parsed from and written to the accelerator syntax of GTK (`<Primary><Shift>s`), so
//! the table, the clash checks and their tests run without a display. Equal combinations compare equal however they
//! were written (`<Ctrl>` and `<Primary>`, `S` and `s`).

use std::fmt;

/// A key with its modifiers. The key is the name GTK uses (`s`, `F9`, `comma`, `KP_1`); one-letter keys are lower case.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Chord {
  pub ctrl: bool,
  pub shift: bool,
  pub alt: bool,
  pub logo: bool,
  pub key: String,
}

/// Why a text is no combination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordError {
  Empty,
  UnknownModifier,
  NoKey,
  /// Not a key GTK knows, or a dead or compose key that only builds a character.
  UnknownKey,
}

/// The keys that only change a modifier; a press of one alone does not make a combination.
const MODIFIER_KEYS: [&str; 16] = [
  "Shift_L",
  "Shift_R",
  "Control_L",
  "Control_R",
  "Alt_L",
  "Alt_R",
  "Meta_L",
  "Meta_R",
  "Super_L",
  "Super_R",
  "Hyper_L",
  "Hyper_R",
  "ISO_Level3_Shift",
  "Caps_Lock",
  "Num_Lock",
  "Scroll_Lock",
];

/// Names of keys that type a character (so they belong to a text field unless a modifier is held).
const TEXT_NAMES: [&str; 40] = [
  "space",
  "comma",
  "period",
  "minus",
  "plus",
  "equal",
  "slash",
  "backslash",
  "question",
  "colon",
  "semicolon",
  "apostrophe",
  "quotedbl",
  "grave",
  "asciitilde",
  "bracketleft",
  "bracketright",
  "parenleft",
  "parenright",
  "underscore",
  "less",
  "greater",
  "exclam",
  "at",
  "numbersign",
  "dollar",
  "percent",
  "asciicircum",
  "ampersand",
  "asterisk",
  "braceleft",
  "braceright",
  "bar",
  "EuroSign",
  "section",
  "degree",
  "ssharp",
  "adiaeresis",
  "odiaeresis",
  "udiaeresis",
];

impl Chord {
  /// A combination from its parts; the key name is folded the same way as when parsing.
  pub fn new(key: &str) -> Self {
    Self {
      ctrl: false,
      shift: false,
      alt: false,
      logo: false,
      key: fold(key),
    }
  }

  /// Reads the accelerator syntax of GTK; `<Primary>`, `<Control>` and `<Ctrl>` are the same modifier.
  pub fn parse(text: &str) -> Result<Self, ChordError> {
    let mut rest = text.trim();
    if rest.is_empty() {
      return Err(ChordError::Empty);
    }
    let mut chord = Self::new("");
    while let Some(inner) = rest.strip_prefix('<') {
      let (modifier, after) = inner.split_once('>').ok_or(ChordError::UnknownModifier)?;
      chord.add_modifier(modifier)?;
      rest = after;
    }
    if rest.is_empty() || rest.contains(['<', '>']) {
      return Err(ChordError::NoKey);
    }
    chord.key = fold(rest);
    if !Self::is_usable_key(&chord.key) {
      return Err(ChordError::UnknownKey);
    }
    Ok(chord)
  }

  /// Switches on the modifier named `name` (`Primary`, `Shift`, ...).
  fn add_modifier(&mut self, name: &str) -> Result<(), ChordError> {
    match name.to_ascii_lowercase().as_str() {
      "primary" | "control" | "ctrl" | "ctl" => self.ctrl = true,
      "shift" => self.shift = true,
      "alt" | "mod1" => self.alt = true,
      "super" | "meta" | "hyper" | "mod4" => self.logo = true,
      _ => return Err(ChordError::UnknownModifier),
    }
    Ok(())
  }

  /// The accelerator text GTK reads (`<Primary><Shift><Alt>` order, then the key).
  pub fn accelerator(&self) -> String {
    let mut text = String::new();
    for (on, name) in [
      (self.ctrl, "<Primary>"),
      (self.shift, "<Shift>"),
      (self.alt, "<Alt>"),
      (self.logo, "<Super>"),
    ] {
      if on {
        text.push_str(name);
      }
    }
    text.push_str(&self.key);
    text
  }

  /// The label the manual and the settings page write: `Ctrl+Shift+S`, `Ctrl+Numpad 1`, `Ctrl+,`.
  pub fn label(&self) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (on, name) in [
      (self.ctrl, "Ctrl"),
      (self.shift, "Shift"),
      (self.alt, "Alt"),
      (self.logo, "Super"),
    ] {
      if on {
        parts.push(name.to_string());
      }
    }
    parts.push(key_label(&self.key));
    parts.join("+")
  }

  /// True when a modifier other than Shift is held.
  pub fn has_command_modifier(&self) -> bool {
    self.ctrl || self.alt || self.logo
  }

  /// True when the key types a character in a text field (letters, digits, punctuation, numpad digits).
  pub fn is_text_key(&self) -> bool {
    let key = self.key.as_str();
    let single = key.chars().count() == 1;
    let numpad = key.strip_prefix("KP_").is_some_and(|rest| {
      rest.chars().all(|c| c.is_ascii_digit()) || ["Decimal", "Add", "Subtract", "Multiply", "Divide"].contains(&rest)
    });
    single || numpad || TEXT_NAMES.contains(&key)
  }

  /// Whether `key` is a key name GTK knows and a shortcut can use (no dead or compose keys).
  pub fn is_usable_key(key: &str) -> bool {
    !key.starts_with("dead_") && key != "Multi_key" && gtk::gdk::Key::from_name(key).is_some()
  }

  /// True for a key that only changes a modifier (Shift, Ctrl, Alt, Caps Lock ...).
  pub fn is_modifier_only(key: &str) -> bool {
    MODIFIER_KEYS.contains(&key)
  }

  /// True for Shift and a single letter `a` to `z`, with no other modifier.
  pub fn is_shift_letter(&self) -> bool {
    self.shift && !self.has_command_modifier() && self.key.len() == 1 && self.key.as_bytes()[0].is_ascii_lowercase()
  }

  /// True for an unmodified single letter `a` to `z`.
  pub fn is_plain_letter(&self) -> bool {
    !self.ctrl
      && !self.shift
      && !self.alt
      && !self.logo
      && self.key.len() == 1
      && self.key.as_bytes()[0].is_ascii_lowercase()
  }
}

impl fmt::Display for Chord {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.label())
  }
}

/// One-letter key names are lower case; the others keep GTK's spelling.
fn fold(key: &str) -> String {
  if key.chars().count() == 1 {
    key.to_lowercase()
  } else {
    key.to_string()
  }
}

/// The name of a key as a person reads it: `s` as `S`, `comma` as `,`, `KP_1` as `Numpad 1`.
fn key_label(key: &str) -> String {
  const NAMES: [(&str, &str); 8] = [
    ("comma", ","),
    ("period", "."),
    ("minus", "-"),
    ("plus", "+"),
    ("question", "?"),
    ("slash", "/"),
    ("space", "Space"),
    ("KP_Decimal", "Numpad ."),
  ];
  if let Some((_, label)) = NAMES.iter().find(|(name, _)| *name == key) {
    return (*label).to_string();
  }
  match key.strip_prefix("KP_") {
    Some(rest) => format!("Numpad {rest}"),
    None if key.chars().count() == 1 => key.to_uppercase(),
    None => key.to_string(),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn spellings_of_one_combination_are_equal() {
    let one = Chord::parse("<Ctrl><Shift>S").unwrap();
    assert_eq!(one, Chord::parse("<Primary><Shift>s").unwrap());
    assert_eq!(one, Chord::parse("<Shift><Control>s").unwrap());
    assert_eq!(one.accelerator(), "<Primary><Shift>s");
  }

  #[test]
  fn labels_read_like_the_manual() {
    let label = |text: &str| Chord::parse(text).unwrap().label();
    assert_eq!(label("<Primary><Shift>s"), "Ctrl+Shift+S");
    assert_eq!(label("<Primary><Alt>r"), "Ctrl+Alt+R");
    assert_eq!(label("<Shift>F9"), "Shift+F9");
    assert_eq!(label("<Primary>comma"), "Ctrl+,");
    assert_eq!(label("<Primary>KP_1"), "Ctrl+Numpad 1");
    assert_eq!(label("KP_Decimal"), "Numpad .");
    assert_eq!(label("F1"), "F1");
  }

  #[test]
  fn unknown_dead_and_compose_keys_are_refused() {
    assert_eq!(Chord::parse("<Primary>nonsense"), Err(ChordError::UnknownKey));
    assert_eq!(Chord::parse("dead_acute"), Err(ChordError::UnknownKey));
    assert_eq!(Chord::parse("Multi_key"), Err(ChordError::UnknownKey));
    assert!(Chord::parse("<Primary>comma").is_ok());
  }

  #[test]
  fn broken_text_is_refused() {
    assert_eq!(Chord::parse(""), Err(ChordError::Empty));
    assert_eq!(Chord::parse("<Primary>"), Err(ChordError::NoKey));
    assert_eq!(Chord::parse("<Bogus>x"), Err(ChordError::UnknownModifier));
    assert_eq!(Chord::parse("<Primary"), Err(ChordError::UnknownModifier));
  }

  #[test]
  fn text_keys_are_the_ones_a_field_would_swallow() {
    let text = |text: &str| Chord::parse(text).unwrap().is_text_key();
    assert!(text("a") && text("5") && text("comma") && text("KP_1") && text("space"));
    assert!(!text("F9") && !text("Home") && !text("Delete") && !text("Left") && !text("KP_Enter"));
  }

  #[test]
  fn modifier_keys_alone_are_no_combination() {
    for key in ["Shift_L", "Control_R", "Alt_L", "Super_L", "Caps_Lock"] {
      assert!(Chord::is_modifier_only(key), "{key}");
    }
    assert!(!Chord::is_modifier_only("s"));
  }

  #[test]
  fn a_plain_letter_has_no_modifier() {
    assert!(Chord::parse("l").unwrap().is_plain_letter());
    assert!(!Chord::parse("<Shift>l").unwrap().is_plain_letter());
    assert!(!Chord::parse("5").unwrap().is_plain_letter());
    assert!(!Chord::parse("F1").unwrap().is_plain_letter());
  }
}
