//! One export or import at a time: a claim that is held for the whole flow (dialog, file chooser, background work,
//! result) and let go when the flow ends in any way, also when the dialog is dismissed or the future is dropped.

use std::cell::Cell;
use std::rc::Rc;

/// Whether a flow is under way.
#[derive(Clone, Default)]
pub struct BusyFlag(Rc<Cell<bool>>);

/// The claim on the flag; dropping it frees the flag.
pub struct Busy(Rc<Cell<bool>>);

impl BusyFlag {
  /// Takes the flag; `None` when another flow holds it.
  pub fn claim(&self) -> Option<Busy> {
    if self.0.replace(true) {
      None
    } else {
      Some(Busy(Rc::clone(&self.0)))
    }
  }
}

impl Drop for Busy {
  fn drop(&mut self) {
    self.0.set(false);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_one_flow_holds_the_flag_and_dropping_the_claim_frees_it() {
    let flag = BusyFlag::default();
    let first = flag.claim();
    assert!(first.is_some());
    assert!(flag.claim().is_none(), "a second flow must wait");
    drop(first);
    assert!(flag.claim().is_some(), "the flag is free after the first flow ended");
  }

  #[test]
  fn a_claim_that_is_never_used_still_frees_the_flag() {
    let flag = BusyFlag::default();
    let slot = Rc::new(std::cell::RefCell::new(flag.claim()));
    assert!(flag.claim().is_none());
    // The dialog that held the slot is dismissed without accepting.
    drop(slot);
    assert!(flag.claim().is_some());
  }
}
