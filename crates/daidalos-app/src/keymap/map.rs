//! The keys in force: the table with the owner's changes on top (FR-23, T-104). Pure: it decides whether a combination
//! may be given to an action and says why not (AC-23.2), keeps only the changed ones for the settings, and ignores a stored
//! change that no longer fits (an action that is gone, a key that is now fixed or used).

use std::collections::BTreeMap;

use super::chord::Chord;
use super::table::{Entry, FIXED, READ_BY_APPLICATION, Scope, entries};

/// Why a combination cannot be given to an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
  /// The key would be typed into fields or does not fit the place.
  Unfit(&'static str),
  /// The key is fixed (Escape, Enter, the timeline keys, text editing keys), with its name.
  Fixed(&'static str),
  /// Another action has the key: its label and the heading of its group.
  Taken { label: String, group: &'static str },
}

impl Refusal {
  /// The sentence the settings page shows; it names the combination and what stands in its way.
  pub fn message(&self, chord: &Chord) -> String {
    match self {
      Self::Unfit(why) => format!("{chord} cannot be used: {why}."),
      Self::Fixed(name) => format!("{chord} is fixed for {name} and cannot be assigned."),
      Self::Taken { label, group } => format!("{chord} is already used by \"{label}\" ({group}). Nothing was changed."),
    }
  }
}

impl Refusal {
  /// The sentence for a reset that is refused: another shortcut has a default key of this one now.
  pub fn reset_message(&self) -> String {
    match self {
      Self::Taken { label, group } => {
        format!("A default key of this shortcut is used by \"{label}\" ({group}) now. Nothing was changed.")
      }
      other => format!("The default cannot be restored: {other:?}."),
    }
  }
}

/// The table with the changed keys. An entry without a change has its defaults.
#[derive(Clone, Debug)]
pub struct Keymap {
  entries: Vec<Entry>,
  /// Id to the keys that replace the defaults; an empty list means the owner cleared the shortcut.
  changed: BTreeMap<String, Vec<Chord>>,
}

impl Default for Keymap {
  fn default() -> Self {
    Self::with_entries(entries())
  }
}

fn parse_all(texts: &[String]) -> Vec<Chord> {
  texts.iter().filter_map(|text| Chord::parse(text).ok()).collect()
}

impl Keymap {
  /// A map of `entries` with every default in force.
  pub fn with_entries(entries: Vec<Entry>) -> Self {
    Self {
      entries,
      changed: BTreeMap::new(),
    }
  }

  /// The table with the changes that were stored (`id` to accelerator text, empty text for a cleared shortcut). A change
  /// for an id that is not in the table, that is not a combination, or that is refused now (see `check`) is ignored.
  pub fn from_stored(entries: Vec<Entry>, stored: &BTreeMap<String, String>) -> Self {
    let mut map = Self::with_entries(entries);
    for (id, text) in stored {
      if map.entry(id).is_none() {
        continue;
      }
      match text.as_str() {
        "" => {
          map.changed.insert(id.clone(), Vec::new());
        }
        text => {
          if let Ok(chord) = Chord::parse(text) {
            map.changed.insert(id.clone(), vec![chord]);
          }
        }
      }
    }
    let refused: Vec<String> = map
      .changed
      .iter()
      .filter(|(id, keys)| keys.first().is_some_and(|chord| map.check(id, chord).is_err()))
      .map(|(id, _)| id.clone())
      .collect();
    refused.iter().for_each(|id| {
      map.changed.remove(id);
    });
    map
  }

  pub fn entries(&self) -> &[Entry] {
    &self.entries
  }

  pub fn entry(&self, id: &str) -> Option<&Entry> {
    self.entries.iter().find(|entry| entry.id == id)
  }

  /// The keys in force for `id`; none for an unknown id or a cleared shortcut.
  pub fn keys(&self, id: &str) -> Vec<Chord> {
    match (self.changed.get(id), self.entry(id)) {
      (Some(keys), _) => keys.clone(),
      (None, Some(entry)) => parse_all(&entry.defaults),
      (None, None) => Vec::new(),
    }
  }

  /// The accelerator texts in force for `id`.
  pub fn accelerators(&self, id: &str) -> Vec<String> {
    self.keys(id).iter().map(Chord::accelerator).collect()
  }

  /// True when `id` has its default keys.
  pub fn is_default(&self, id: &str) -> bool {
    !self.changed.contains_key(id)
  }

  /// Whether `chord` may be given to `id`, or why not. The shortcut's own current keys never count as a clash.
  pub fn check(&self, id: &str, chord: &Chord) -> Result<(), Refusal> {
    let Some(entry) = self.entry(id) else {
      return Err(Refusal::Unfit("that shortcut does not exist"));
    };
    fit(entry.scope, chord)?;
    if let Some(name) = fixed_name(chord) {
      return Err(Refusal::Fixed(name));
    }
    // A key that another shortcut has is named by that shortcut; one that only the application reads is named by what it does.
    if let Some(taken) = self.taken(chord, entry) {
      return Err(taken);
    }
    read_by_application(entry.scope, chord).map_or(Ok(()), |name| Err(Refusal::Fixed(name)))
  }

  /// The refusal that names the other shortcut that has `chord`, if there is one.
  fn taken(&self, chord: &Chord, entry: &Entry) -> Option<Refusal> {
    self.owner(chord, entry).map(|other| Refusal::Taken {
      label: other.label.clone(),
      group: other.group.title(),
    })
  }

  /// The other shortcut that has `chord` in a place where it would also fire for `entry`.
  fn owner(&self, chord: &Chord, entry: &Entry) -> Option<&Entry> {
    self
      .entries
      .iter()
      .filter(|other| other.id != entry.id && entry.scope.clashes_with(other.scope))
      .find(|other| self.keys(&other.id).contains(chord))
  }

  /// Gives `chord` to `id`; a refusal changes nothing. Giving an action its only default key back is a reset.
  pub fn rebind(&mut self, id: &str, chord: Chord) -> Result<(), Refusal> {
    self.check(id, &chord)?;
    let default = self.entry(id).map(|entry| parse_all(&entry.defaults));
    if default.as_deref() == Some(std::slice::from_ref(&chord)) {
      self.changed.remove(id);
    } else {
      self.changed.insert(id.to_string(), vec![chord]);
    }
    Ok(())
  }

  /// Takes the keys off `id`; the action stays reachable through its menu and buttons.
  pub fn clear(&mut self, id: &str) {
    if self.entry(id).is_some() {
      self.changed.insert(id.to_string(), Vec::new());
    }
  }

  /// Gives `id` its default keys back. The defaults can be taken by now (another action was given one of them); then the
  /// whole reset is refused with the name of that action and nothing changes.
  pub fn reset(&mut self, id: &str) -> Result<(), Refusal> {
    let Some(entry) = self.entry(id).cloned() else {
      return Ok(());
    };
    if let Some(refusal) = parse_all(&entry.defaults)
      .iter()
      .find_map(|chord| self.taken(chord, &entry))
    {
      return Err(refusal);
    }
    self.changed.remove(id);
    Ok(())
  }

  /// Every shortcut gets its default keys back.
  pub fn reset_all(&mut self) {
    self.changed.clear();
  }

  /// What the settings keep: only the changed shortcuts, as accelerator text (empty for a cleared one).
  pub fn stored(&self) -> BTreeMap<String, String> {
    self
      .changed
      .iter()
      .map(|(id, keys)| (id.clone(), keys.first().map(Chord::accelerator).unwrap_or_default()))
      .collect()
  }
}

/// Whether `chord` suits the place of `scope`.
fn fit(scope: Scope, chord: &Chord) -> Result<(), Refusal> {
  if Chord::is_modifier_only(&chord.key) {
    return Err(Refusal::Unfit("a modifier key alone is not a shortcut"));
  }
  match scope {
    Scope::Sketch if !chord.is_plain_letter() => Err(Refusal::Unfit("sketch tools use one plain letter, a to z")),
    Scope::Constraint if !chord.is_shift_letter() => {
      Err(Refusal::Unfit("sketch constraints use Shift and one letter, a to z"))
    }
    Scope::Global | Scope::Browser if chord.is_text_key() && !chord.has_command_modifier() => Err(Refusal::Unfit(
      "it needs Ctrl or Alt, a plain key would be typed into fields",
    )),
    _ => Ok(()),
  }
}

/// The name of the fixed key that `chord` is. A fixed key without modifiers stays fixed with Shift held (GTK reports
/// Shift+Tab as `<Shift>ISO_Left_Tab`), a fixed combination only matches itself.
fn fixed_name(chord: &Chord) -> Option<&'static str> {
  let unshifted = Chord {
    shift: false,
    ..chord.clone()
  };
  FIXED
    .iter()
    .find(|(text, _)| {
      Chord::parse(text)
        .is_ok_and(|fixed| fixed == *chord || (!fixed.shift && fixed == unshifted && !fixed.has_command_modifier()))
    })
    .map(|(_, name)| *name)
}

/// What the application itself does with the plain key `chord` in the place of `scope`, when it reads it (Delete in
/// sketch mode, the arrows in lists and fields ...), so that a shortcut on it would take the key away.
fn read_by_application(scope: Scope, chord: &Chord) -> Option<&'static str> {
  if chord.has_command_modifier() {
    return None;
  }
  READ_BY_APPLICATION
    .iter()
    .find(|(key, _, scopes)| *key == chord.key && scopes.contains(&scope))
    .map(|(_, what, _)| *what)
}
