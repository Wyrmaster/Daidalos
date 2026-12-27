//! Toasts with a record of the live ones, so a run can dismiss them all: `AdwToastOverlay::dismiss_all` is
//! libadwaita 1.8, the baseline is 1.5.

use std::cell::RefCell;

use adw::prelude::*;
use gtk::glib;

thread_local! {
  static LIVE: RefCell<Vec<glib::WeakRef<adw::Toast>>> = const { RefCell::new(Vec::new()) };
}

/// Shows `toast` on `overlay` and remembers it until it is dismissed.
pub fn show(overlay: &adw::ToastOverlay, toast: adw::Toast) {
  LIVE.with_borrow_mut(|live| {
    live.retain(|weak| weak.upgrade().is_some());
    live.push(toast.downgrade());
  });
  overlay.add_toast(toast);
}

/// Dismisses every toast shown with [`show`] that is still alive.
pub fn dismiss_all() {
  let toasts: Vec<adw::Toast> = LIVE.with_borrow_mut(|live| live.drain(..).filter_map(|weak| weak.upgrade()).collect());
  for toast in toasts {
    toast.dismiss();
  }
}
