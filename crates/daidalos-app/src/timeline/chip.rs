//! The widget of one step: icon, name, and under the name the error of a failed step. Clicks, keys, the drag that
//! reorders and the drop target are connected here; what they do is in `actions.rs`.

use std::rc::Weak;

use adw::prelude::*;
use daidalos_model::document::StepId;
use gtk::{gdk, glib};

use super::items::{Item, Mark};
use super::{ChipView, MenuAction, Timeline};

/// The widget name of a step's chip (`step-3`).
pub fn name_of(id: StepId) -> String {
  format!("step-{}", id.0)
}

/// The longest error text on a chip, in characters (the tooltip has all of it).
const ERROR_CHARS: i32 = 28;

fn error_label(item: &Item) -> gtk::Label {
  let label = gtk::Label::new(item.error());
  label.add_css_class("caption");
  label.add_css_class("error");
  label.set_xalign(0.0);
  label.set_ellipsize(gtk::pango::EllipsizeMode::End);
  label.set_max_width_chars(ERROR_CHARS);
  label.set_visible(item.error().is_some());
  label
}

fn name_label(item: &Item) -> gtk::Label {
  let label = gtk::Label::new(Some(&item.name));
  label.add_css_class("name");
  label.set_xalign(0.0);
  label.set_ellipsize(gtk::pango::EllipsizeMode::End);
  label.set_max_width_chars(22);
  label
}

/// The tooltip: the name, and what is wrong or off about the step.
fn tooltip_of(item: &Item) -> String {
  match &item.mark {
    Mark::Failed(message) => format!("{}\nFailed: {message}", item.name),
    Mark::Suppressed => format!("{} (suppressed)", item.name),
    Mark::Normal if item.rolled_back => format!("{} (after the rollback marker)", item.name),
    Mark::Normal => item.name.clone(),
  }
}

fn classes(chip: &gtk::Box, item: &Item) {
  chip.add_css_class("daidalos-step");
  if item.rolled_back {
    chip.add_css_class("rolled-back");
  }
  if item.is_suppressed() {
    chip.add_css_class("suppressed");
  }
  if item.error().is_some() {
    chip.add_css_class("failed");
  }
}

/// Builds the chip of `item`.
pub fn build(item: &Item, timeline: &Weak<Timeline>) -> gtk::Box {
  let chip = gtk::Box::new(gtk::Orientation::Horizontal, 6);
  let icon_name = if item.error().is_some() {
    "dialog-warning-symbolic"
  } else {
    &item.icon
  };
  let icon = gtk::Image::from_icon_name(icon_name);
  icon.set_pixel_size(16);
  icon.set_valign(gtk::Align::Center);
  let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
  text.append(&name_label(item));
  text.append(&error_label(item));
  chip.append(&icon);
  chip.append(&text);
  classes(&chip, item);
  chip.set_tooltip_text(Some(&tooltip_of(item)));
  chip.set_focusable(true);
  chip.set_accessible_role(gtk::AccessibleRole::Button);
  chip.update_property(&[
    gtk::accessible::Property::Label(&item.name),
    gtk::accessible::Property::Description(&tooltip_of(item)),
  ]);
  connect_clicks(&chip, item.id, timeline);
  connect_keys(&chip, item.id, timeline);
  connect_drag(&chip, item.id);
  connect_drop(&chip, item.id, timeline);
  chip
}

fn connect_clicks(chip: &gtk::Box, id: StepId, timeline: &Weak<Timeline>) {
  let click = gtk::GestureClick::new();
  click.set_button(0);
  let timeline = timeline.clone();
  click.connect_pressed(move |gesture, presses, x, y| {
    let Some(timeline) = timeline.upgrade() else {
      return;
    };
    timeline.select(id);
    match (gesture.current_button(), presses) {
      (gdk::BUTTON_PRIMARY, 2) => timeline.activate(id),
      (gdk::BUTTON_SECONDARY, _) => timeline.open_menu(id, Some((x, y))),
      _ => {}
    }
  });
  chip.add_controller(click);
}

/// What a key does on a focused chip.
fn key_action(key: gdk::Key, state: gdk::ModifierType) -> Option<KeyAction> {
  if state.contains(gdk::ModifierType::ALT_MASK) {
    return match key {
      gdk::Key::Left => Some(KeyAction::Run(MenuAction::MoveEarlier)),
      gdk::Key::Right => Some(KeyAction::Run(MenuAction::MoveLater)),
      _ => None,
    };
  }
  if key == gdk::Key::F10 {
    return state.contains(gdk::ModifierType::SHIFT_MASK).then_some(KeyAction::Menu);
  }
  plain_key(key)
}

fn plain_key(key: gdk::Key) -> Option<KeyAction> {
  match key {
    gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => Some(KeyAction::Run(MenuAction::Edit)),
    gdk::Key::F2 => Some(KeyAction::Run(MenuAction::Rename)),
    gdk::Key::Delete => Some(KeyAction::Run(MenuAction::Delete)),
    gdk::Key::Menu => Some(KeyAction::Menu),
    _ => None,
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyAction {
  Run(MenuAction),
  Menu,
}

fn connect_keys(chip: &gtk::Box, id: StepId, timeline: &Weak<Timeline>) {
  let keys = gtk::EventControllerKey::new();
  let timeline = timeline.clone();
  keys.connect_key_pressed(move |_, key, _, state| {
    let (Some(timeline), Some(action)) = (timeline.upgrade(), key_action(key, state)) else {
      return glib::Propagation::Proceed;
    };
    timeline.select(id);
    match action {
      KeyAction::Run(MenuAction::Edit) => timeline.activate(id),
      KeyAction::Run(action) => timeline.run(action, id),
      KeyAction::Menu => timeline.open_menu(id, None),
    }
    glib::Propagation::Stop
  });
  chip.add_controller(keys);
}

fn connect_drag(chip: &gtk::Box, id: StepId) {
  let source = gtk::DragSource::new();
  source.set_actions(gdk::DragAction::MOVE);
  source.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&id.0.to_value())));
  let widget = chip.downgrade();
  source.connect_drag_begin(move |source, _| {
    if let Some(widget) = widget.upgrade() {
      source.set_icon(Some(&gtk::WidgetPaintable::new(Some(&widget))), 0, 0);
    }
  });
  chip.add_controller(source);
}

fn clear_drop_marks(widget: &gtk::Box) {
  widget.remove_css_class("drop-ok");
  widget.remove_css_class("drop-blocked");
}

fn connect_drop(chip: &gtk::Box, id: StepId, timeline: &Weak<Timeline>) {
  let target = gtk::DropTarget::new(u64::static_type(), gdk::DragAction::MOVE);
  target.set_preload(true);
  drop_feedback(&target, chip, id, timeline);
  drop_commit(&target, chip, id, timeline);
  chip.add_controller(target);
}

/// While a step is over the chip: a frame that says whether it may be dropped here.
fn drop_feedback(target: &gtk::DropTarget, chip: &gtk::Box, id: StepId, timeline: &Weak<Timeline>) {
  let (weak_timeline, widget) = (timeline.clone(), chip.downgrade());
  target.connect_motion(move |target, _, _| {
    let (Some(timeline), Some(widget)) = (weak_timeline.upgrade(), widget.upgrade()) else {
      return gdk::DragAction::empty();
    };
    let blocked = dragged(target).is_some_and(|dragged| timeline.drop_problem(dragged, id).is_some());
    clear_drop_marks(&widget);
    widget.add_css_class(if blocked { "drop-blocked" } else { "drop-ok" });
    if blocked {
      gdk::DragAction::empty()
    } else {
      gdk::DragAction::MOVE
    }
  });
  let widget = chip.downgrade();
  target.connect_leave(move |_| {
    widget.upgrade().inspect(clear_drop_marks);
  });
}

fn drop_commit(target: &gtk::DropTarget, chip: &gtk::Box, id: StepId, timeline: &Weak<Timeline>) {
  let (timeline, widget) = (timeline.clone(), chip.downgrade());
  target.connect_drop(move |_, value, _, _| {
    widget.upgrade().inspect(clear_drop_marks);
    match (timeline.upgrade(), value.get::<u64>()) {
      (Some(timeline), Ok(dragged)) => timeline.drop_step(StepId(dragged), id).is_ok(),
      _ => false,
    }
  });
}

fn dragged(target: &gtk::DropTarget) -> Option<StepId> {
  target.value()?.get::<u64>().ok().map(StepId)
}

/// How a chip looks, read from its widgets.
pub fn view_of(chip: &gtk::Box, item: &Item) -> ChipView {
  let text = chip.last_child().and_downcast::<gtk::Box>();
  let labels: Vec<gtk::Label> = text
    .iter()
    .flat_map(|text| std::iter::successors(text.first_child(), |child| child.next_sibling()))
    .filter_map(|child| child.downcast::<gtk::Label>().ok())
    .collect();
  ChipView {
    name: labels.first().map(|label| label.text().to_string()).unwrap_or_default(),
    error: labels
      .get(1)
      .filter(|label| label.is_visible())
      .map(|label| label.text().to_string()),
    tooltip: chip.tooltip_text().map(|text| text.to_string()).unwrap_or_default(),
    rolled_back: chip.has_css_class("rolled-back") && item.rolled_back,
    suppressed: chip.has_css_class("suppressed"),
    selected: chip.has_css_class("selected"),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn keys_map_to_the_menu_actions() {
    let none = gdk::ModifierType::empty();
    assert_eq!(
      key_action(gdk::Key::Return, none),
      Some(KeyAction::Run(MenuAction::Edit))
    );
    assert_eq!(key_action(gdk::Key::F2, none), Some(KeyAction::Run(MenuAction::Rename)));
    assert_eq!(
      key_action(gdk::Key::Delete, none),
      Some(KeyAction::Run(MenuAction::Delete))
    );
    assert_eq!(key_action(gdk::Key::Left, none), None, "plain arrows move the focus");
    assert_eq!(
      key_action(gdk::Key::Left, gdk::ModifierType::ALT_MASK),
      Some(KeyAction::Run(MenuAction::MoveEarlier))
    );
    assert_eq!(
      key_action(gdk::Key::Right, gdk::ModifierType::ALT_MASK),
      Some(KeyAction::Run(MenuAction::MoveLater))
    );
    assert_eq!(key_action(gdk::Key::Menu, none), Some(KeyAction::Menu));
    assert_eq!(
      key_action(gdk::Key::F10, gdk::ModifierType::SHIFT_MASK),
      Some(KeyAction::Menu)
    );
    assert_eq!(key_action(gdk::Key::F10, none), None);
  }

  #[test]
  fn the_tooltip_says_what_is_wrong() {
    let item = |mark, rolled_back| Item {
      id: StepId(1),
      name: "Fillet".into(),
      icon: String::new(),
      mark,
      rolled_back,
    };
    assert_eq!(tooltip_of(&item(Mark::Normal, false)), "Fillet");
    assert!(tooltip_of(&item(Mark::Failed("radius too large".into()), false)).ends_with("Failed: radius too large"));
    assert!(tooltip_of(&item(Mark::Suppressed, false)).contains("suppressed"));
    assert!(tooltip_of(&item(Mark::Normal, true)).contains("rollback marker"));
  }
}
