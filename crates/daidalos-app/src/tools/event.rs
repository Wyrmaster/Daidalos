//! What a tool is told about: the pointer in the viewport (and in the sketch plane when the tool has one), keys, and
//! changes of the selection.

use glam::Vec2;

/// Pixels the pointer may move between press and release for a click; further is a drag.
pub const DRAG_THRESHOLD: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
  pub ctrl: bool,
  pub shift: bool,
  pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
  Press,
  Move,
  Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKey {
  Escape,
  Enter,
  Delete,
  Backspace,
  Tab,
  /// Shift+Tab.
  BackTab,
  Char(char),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToolEvent {
  /// The pointer, in logical pixels of the viewport; `sketch` is the point in the tool's sketch plane (mm) when the
  /// tool has a plane and the pointer ray meets it.
  Pointer {
    phase: PointerPhase,
    button: u32,
    /// How many presses in a row (2 is a double click).
    clicks: u32,
    at: Vec2,
    sketch: Option<(f64, f64)>,
    /// On a release: the pointer moved at least `DRAG_THRESHOLD` pixels since the press.
    dragged: bool,
    modifiers: Modifiers,
  },
  Key {
    key: ToolKey,
    modifiers: Modifiers,
  },
  /// The viewport selection changed.
  SelectionChanged,
  /// A button of the tool's palette (the sketch tools, Finish Sketch): the name the tool gave it.
  Action(String),
}
