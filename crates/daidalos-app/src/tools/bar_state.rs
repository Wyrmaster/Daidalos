//! What the palette bar over the viewport shows, and when it has to be rebuilt (T-69, AC-13.1; pure).
//!
//! A button click marks the bar stale so that it is rebuilt after the click (a toggle shows its new state). "Nothing
//! shown" (a tool without a palette, or no tool) and "not known" are two different states: a bar that is stale must
//! be updated even when the palette is gone now, otherwise the bar and the Finish Sketch button of a tool that has just
//! ended stay on screen.

use super::tool::Palette;

#[derive(Debug, Default)]
pub struct BarState {
  /// `None`: not known (stale); `Some(None)`: the bar is hidden; `Some(Some(palette))`: this palette is on screen.
  shown: Option<Option<Palette>>,
}

impl BarState {
  /// The bar has to be rebuilt at the next refresh whatever the palette is.
  pub fn mark_stale(&mut self) {
    self.shown = None;
  }

  /// Whether the screen must be changed to show `palette`.
  pub fn needs_update(&self, palette: &Option<Palette>) -> bool {
    self.shown.as_ref() != Some(palette)
  }

  /// The screen now shows `palette`.
  pub fn set(&mut self, palette: Option<Palette>) {
    self.shown = Some(palette);
  }

  /// The palette on screen, if the bar is shown and known.
  pub fn palette(&self) -> Option<&Palette> {
    self.shown.as_ref().and_then(Option::as_ref)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn palette() -> Palette {
    Palette {
      finish: Some("Finish Sketch".into()),
      ..Palette::default()
    }
  }

  #[test]
  fn a_bar_that_is_stale_is_updated_even_when_the_palette_is_gone() {
    let mut state = BarState::default();
    state.set(Some(palette()));
    assert!(
      !state.needs_update(&Some(palette())),
      "the same palette changes nothing"
    );
    state.mark_stale();
    assert!(
      state.needs_update(&None),
      "the tool ended with the click: the bar and the Finish button must go"
    );
    state.set(None);
    assert!(!state.needs_update(&None));
    assert!(state.palette().is_none());
  }

  #[test]
  fn a_palette_that_changed_is_updated() {
    let mut state = BarState::default();
    state.set(None);
    assert!(state.needs_update(&Some(palette())));
    state.set(Some(palette()));
    assert_eq!(state.palette(), Some(&palette()));
    assert!(state.needs_update(&None));
  }
}
