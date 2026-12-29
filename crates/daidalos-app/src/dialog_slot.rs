//! The slot that remembers the one open dialog of a kind. A dialog forgets itself when it closes, but only if the slot
//! still holds that dialog: libadwaita may report `closed` late (after the closing animation), when a newer dialog
//! has taken the slot already.

use std::rc::{Rc, Weak};

/// Empties `slot` when it holds the dialog `closing` refers to.
pub fn forget<T>(slot: &mut Option<Rc<T>>, closing: &Weak<T>) {
  if slot
    .as_ref()
    .is_some_and(|open| Weak::ptr_eq(&Rc::downgrade(open), closing))
  {
    *slot = None;
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_late_close_of_an_old_dialog_leaves_the_newer_one_in_the_slot() {
    let old = Rc::new("old");
    let newer = Rc::new("new");
    let mut slot = Some(Rc::clone(&newer));
    forget(&mut slot, &Rc::downgrade(&old));
    assert!(slot.as_ref().is_some_and(|open| Rc::ptr_eq(open, &newer)));
    forget(&mut slot, &Rc::downgrade(&newer));
    assert!(slot.is_none());
    forget(&mut slot, &Rc::downgrade(&newer));
    assert!(slot.is_none(), "an empty slot stays empty");
  }
}
