//! The constraint tools: id, label, key and what they need.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstraintTool {
  Coincident,
  Horizontal,
  Vertical,
  Parallel,
  Perpendicular,
  Tangent,
  Equal,
  Concentric,
  Midpoint,
  Symmetric,
  Fix,
}

/// The texts of one tool.
struct Info {
  id: &'static str,
  label: &'static str,
  key: char,
  needs: &'static str,
}

const fn info(id: &'static str, label: &'static str, key: char, needs: &'static str) -> Info {
  Info { id, label, key, needs }
}

/// In the order of the variants (`tool as usize` is the index).
const INFO: [Info; 11] = [
  info("coincident", "Coincident", 'C', "two points, or a point and a curve"),
  info("horizontal", "Horizontal", 'H', "a line, or two points"),
  info("vertical", "Vertical", 'V', "a line, or two points"),
  info("parallel", "Parallel", 'P', "two lines"),
  info("perpendicular", "Perpendicular", 'N', "two lines"),
  info(
    "tangent",
    "Tangent",
    'T',
    "a line and a circle or arc, or two circles or arcs",
  ),
  info("equal", "Equal", 'E', "two lines, or two circles or arcs"),
  info("concentric", "Concentric", 'O', "two circles, arcs, ellipses or points"),
  info("midpoint", "Midpoint", 'M', "a point and a line"),
  info("symmetric", "Symmetric", 'S', "two points and a line as the axis"),
  info("fix", "Fix", 'F', "a point, or a line, circle or arc to fix"),
];

impl ConstraintTool {
  /// In the order of the palette.
  pub const ALL: [Self; 11] = [
    Self::Coincident,
    Self::Horizontal,
    Self::Vertical,
    Self::Parallel,
    Self::Perpendicular,
    Self::Tangent,
    Self::Equal,
    Self::Concentric,
    Self::Midpoint,
    Self::Symmetric,
    Self::Fix,
  ];

  fn info(self) -> &'static Info {
    &INFO[self as usize]
  }

  /// The name of the palette button (and of its icon, `daidalos-sketch-<id>-symbolic`).
  pub fn id(self) -> &'static str {
    self.info().id
  }

  pub fn from_id(id: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|tool| tool.id() == id)
  }

  /// The name for messages and the undo label (`Constrain: Parallel`).
  pub fn label(self) -> &'static str {
    self.info().label
  }

  /// The default key (Shift and this letter) while the viewport has the focus; the keys in force are in the `keymap`.
  pub fn key(self) -> char {
    self.info().key
  }

  /// What it needs, for the hint and the message when the selection does not fit.
  pub fn needs(self) -> &'static str {
    self.info().needs
  }

  /// The tip of its button: name, what it needs and the key in force (none when the owner cleared it).
  pub fn tip(self) -> String {
    let keys = crate::keymap::live::labels(&format!("{}{}", crate::keymap::table::CONSTRAIN_PREFIX, self.id()));
    match keys.first() {
      Some(key) => format!("{} ({}, {key})", self.label(), self.needs()),
      None => format!("{} ({})", self.label(), self.needs()),
    }
  }
}
