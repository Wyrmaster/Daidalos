//! The user manual (FR-11): the Markdown pages of `docs/manual/` embedded in the binary (`data.rs`), turned into a block
//! tree without widgets (`blocks.rs`, `inline.rs`), drawn with GTK widgets (`view.rs`) in their own window
//! (`window.rs`, F1 and Help in the main menu). `links.rs` and `nav.rs` hold the pure rules for links, history and
//! search; the tests in `tests.rs` check the pages against the application (links, tools, shortcuts, images).

pub mod blocks;
pub mod data;
pub mod inline;
pub mod links;
pub mod nav;
pub mod view;
pub mod window;

use crate::settings::LayoutStore;
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;
use window::ManualWindow;

/// The accelerator of `app.help`.
pub const ACCELERATOR: &str = "F1";

/// Opens the manual: creates its window the first time, presents it every time.
pub struct Manual {
  parent: glib::WeakRef<adw::ApplicationWindow>,
  store: Rc<LayoutStore>,
  window: RefCell<Option<Rc<ManualWindow>>>,
}

impl Manual {
  /// Adds `app.help` (F1, Help in the main menu); the window opens on first use, over `parent`.
  pub fn install(app: &adw::Application, parent: &adw::ApplicationWindow, store: Rc<LayoutStore>) -> Rc<Self> {
    let manual = Rc::new(Self {
      parent: parent.downgrade(),
      store,
      window: RefCell::default(),
    });
    let action = gio::SimpleAction::new("help", None);
    let target = Rc::downgrade(&manual);
    action.connect_activate(move |_, _| {
      if let Some(manual) = target.upgrade() {
        manual.open();
      }
    });
    app.add_action(&action);
    manual
  }

  /// The page the settings remember.
  pub fn remembered_page(&self) -> String {
    self.store.manual_page()
  }

  /// Shows the manual window (the same one every time, at the page it was left on).
  pub fn open(&self) -> Option<Rc<ManualWindow>> {
    let existing = self.window.borrow().clone();
    let window = match existing {
      Some(window) => window,
      None => {
        let parent = self.parent.upgrade()?;
        let store = Rc::clone(&self.store);
        let window = ManualWindow::new(&parent, &self.store.manual_page(), move |page| {
          store.set_manual_page(page)
        });
        *self.window.borrow_mut() = Some(Rc::clone(&window));
        window
      }
    };
    window.present();
    Some(window)
  }
}

#[cfg(test)]
mod tests;
