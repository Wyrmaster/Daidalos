//! Combine in the context menus (FR-21): with two or more bodies selected, a secondary click on one of them in the
//! viewport (and the context menu of the browser, `browser/actions.rs`) offers Join, Cut and Intersect. Each entry is the
//! action of the Combine preset of the Create/Edit bar, which opens the dialog with the selected bodies taken over;
//! nothing runs before the owner confirms.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use daidalos_model::document::BodyId;
use glam::Vec2;
use gtk::gio;

use super::builtin::{COMBINE_CUT, COMBINE_INTERSECT, COMBINE_JOIN, built_solids};
use super::event::DRAG_THRESHOLD;
use super::ui::action_name;
use crate::session::{Session, Snapshot};
use crate::viewport::selection::SelectionItem;
use crate::viewport::widget::Viewport;

/// The bodies that are selected as a whole, once each, in the order of selection.
pub fn selected_bodies(items: &[SelectionItem]) -> Vec<BodyId> {
  let mut bodies: Vec<BodyId> = Vec::new();
  for item in items {
    if let SelectionItem::Body(body) = item
      && !bodies.contains(body)
    {
      bodies.push(*body);
    }
  }
  bodies
}

/// Whether Join, Cut and Intersect are offered: two or more of the selected bodies are built solids, the bodies the
/// Combine dialog accepts (AC-21.3). Mesh bodies and bodies of suppressed or rolled-back steps do not count.
pub fn combine_offered(snapshot: &Snapshot, bodies: &[BodyId]) -> bool {
  let solids = built_solids(snapshot);
  bodies.iter().filter(|body| solids.contains(body)).count() >= 2
}

/// The three entries (AC-21.1): Join, Cut and Intersect, each the action of its Combine preset.
pub fn combine_section() -> gio::Menu {
  let section = gio::Menu::new();
  for (label, id) in [
    ("Join", COMBINE_JOIN),
    ("Cut", COMBINE_CUT),
    ("Intersect", COMBINE_INTERSECT),
  ] {
    section.append(Some(label), Some(&format!("win.{}", action_name(id))));
  }
  section
}

/// The body under `at` when it is one of the selected bodies and there are two or more of them.
fn offered_at(viewport: &Viewport, session: &Session, at: Vec2) -> bool {
  let selected = selected_bodies(&viewport.selection().items());
  if !combine_offered(&session.snapshot(), &selected) || !viewport.mode().picks() {
    return false;
  }
  viewport
    .item_at(at, true)
    .and_then(|item| item.body())
    .is_some_and(|body| selected.contains(&body))
}

/// Adds the secondary-click menu to the viewport.
pub fn install(viewport: &Rc<Viewport>, session: &Rc<Session>) {
  let menu = gio::Menu::new();
  menu.append_section(None, &combine_section());
  let popover = gtk::PopoverMenu::from_model(Some(&menu));
  popover.set_parent(&viewport.widget);
  popover.set_has_arrow(false);
  popover.set_halign(gtk::Align::Start);
  let owned = popover.clone();
  viewport.widget.connect_destroy(move |_| owned.unparent());
  let click = gtk::GestureClick::new();
  click.set_button(gtk::gdk::BUTTON_SECONDARY);
  let pressed: Rc<Cell<Option<Vec2>>> = Rc::default();
  click.connect_pressed({
    let pressed = Rc::clone(&pressed);
    move |_, _, x, y| pressed.set(Some(Vec2::new(x as f32, y as f32)))
  });
  let weak = Rc::downgrade(viewport);
  let session = Rc::downgrade(session);
  click.connect_released(move |_, _, x, y| {
    let (Some(viewport), Some(session), Some(from)) = (weak.upgrade(), session.upgrade(), pressed.take()) else {
      return;
    };
    let at = Vec2::new(x as f32, y as f32);
    // A right drag pans the view; only a click without a drag opens the menu.
    if from.distance(at) < DRAG_THRESHOLD && offered_at(&viewport, &session, at) {
      popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
      popover.popup();
    }
  });
  viewport.add_controller(click);
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_whole_bodies_count_and_each_once() {
    let items = [
      SelectionItem::Body(BodyId(1)),
      SelectionItem::Body(BodyId(1)),
      SelectionItem::Face {
        body: BodyId(2),
        index: 0,
      },
      SelectionItem::Body(BodyId(3)),
    ];
    assert_eq!(selected_bodies(&items), [BodyId(1), BodyId(3)]);
  }
}
