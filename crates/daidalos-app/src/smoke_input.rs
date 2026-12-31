//! Real input for the smoke run (T-68, AC-15.1): pointer moves, button presses and key presses that reach the window
//! through the compositor, not through the tool or viewport API. The other smoke parts call `Viewport::click_at` or
//! send a `ToolEvent`, which skips the GTK gestures, the focus handling and the buttons, so they cannot see a click
//! that the real window ignores.
//!
//! The input comes from mutter's RemoteDesktop service on the session bus. It is used only when
//! `DAIDALOS_SMOKE_INPUT=remote-desktop` is set, and then only in a private compositor and a private session bus
//! (`packaging/ci/real-input.sh` starts both): the service moves the real pointer, so it must never run in the
//! owner's own session.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib, graphene};

use crate::smoke::sleep;
use crate::window::Shell;

const SERVICE: &str = "org.gnome.Mutter.RemoteDesktop";
const SESSION_INTERFACE: &str = "org.gnome.Mutter.RemoteDesktop.Session";
const BUTTON_LEFT: i32 = 272;
const BUTTON_RIGHT: i32 = 273;
/// How close (logical pixels) the pointer has to be to the target.
const TOLERANCE: f64 = 0.6;
/// The most the compositor may take to deliver the motion that a move caused.
const MOTION_WAIT_MS: u64 = 1500;

/// The name of the Wayland display that `packaging/ci/real-input.sh` gives its private compositor.
const PRIVATE_DISPLAY: &str = "daidalos-real-input-";

/// What a run does about real input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
  /// Real input was not asked for: the real-input checks are skipped.
  Skipped,
  /// Real input was asked for and the run is in the private compositor and bus of `real-input.sh`.
  Real,
  /// Real input was asked for but the guard is not satisfied (not the private display or bus): that is a failure, never a skip.
  Refused,
}

/// The decision from what was asked and where the run is.
pub const fn decide(asked: bool, private_display: bool, private_bus: bool) -> Mode {
  match (asked, private_display && private_bus) {
    (false, _) => Mode::Skipped,
    (true, true) => Mode::Real,
    (true, false) => Mode::Refused,
  }
}

/// The mode of this run: the service moves the real pointer, so the display name is checked as well and the owner's own
/// session is never driven.
pub fn mode() -> Mode {
  let asked = std::env::var("DAIDALOS_SMOKE_INPUT").is_ok_and(|value| value == "remote-desktop");
  let private_display = std::env::var("WAYLAND_DISPLAY").is_ok_and(|name| name.starts_with(PRIVATE_DISPLAY));
  let private_bus = std::env::var("DAIDALOS_REAL_INPUT_INNER").is_ok_and(|value| value == "1");
  decide(asked, private_display, private_bus)
}

/// Whether real input is used in this run.
pub fn requested() -> bool {
  mode() == Mode::Real
}

/// The pointer as the window saw it last: how many motions arrived, and the position in window coordinates.
type Seen = Rc<Cell<(u32, f64, f64)>>;

pub struct RealInput {
  connection: gio::DBusConnection,
  session: String,
  seen: Seen,
  /// Presses the window saw (capture phase, before any widget): how many, and where the last one was.
  presses: Rc<Cell<(u32, f64, f64)>>,
}

impl RealInput {
  /// Opens a RemoteDesktop session and starts watching the pointer in `shell`'s window; `None` when the compositor
  /// has no such service.
  pub async fn start(shell: &Shell) -> Option<Self> {
    let connection = gio::bus_get_future(gio::BusType::Session).await.ok()?;
    let created = connection
      .call_future(
        Some(SERVICE),
        "/org/gnome/Mutter/RemoteDesktop",
        "org.gnome.Mutter.RemoteDesktop",
        "CreateSession",
        None,
        None,
        gio::DBusCallFlags::NONE,
        5000,
      )
      .await
      .ok()?;
    let session = created.child_value(0).str()?.to_string();
    let (seen, presses) = watch_pointer(shell);
    let input = Self {
      connection,
      session,
      seen,
      presses,
    };
    input.call("Start", None).await.then_some(input)
  }

  async fn call(&self, method: &str, arguments: Option<glib::Variant>) -> bool {
    self
      .connection
      .call_future(
        Some(SERVICE),
        &self.session,
        SESSION_INTERFACE,
        method,
        arguments.as_ref(),
        None,
        gio::DBusCallFlags::NONE,
        5000,
      )
      .await
      .is_ok()
  }

  async fn relative(&self, dx: f64, dy: f64) -> bool {
    self
      .call("NotifyPointerMotionRelative", Some((dx, dy).to_variant()))
      .await
  }

  async fn button(&self, code: i32, down: bool) -> bool {
    self.call("NotifyPointerButton", Some((code, down).to_variant())).await
  }

  /// A key (an X keysym, for example 0xff0d for Return) pressed and released.
  pub async fn key(&self, keysym: u32) -> bool {
    let down = self
      .call("NotifyKeyboardKeysym", Some((keysym, true).to_variant()))
      .await;
    sleep(40).await;
    let up = self
      .call("NotifyKeyboardKeysym", Some((keysym, false).to_variant()))
      .await;
    sleep(120).await;
    down && up
  }

  /// Keys held together: the modifiers go down in order, then the key is pressed and released, then the modifiers
  /// come up (an accelerator such as Ctrl+Shift+X).
  pub async fn chord(&self, modifiers: &[u32], keysym: u32) -> bool {
    for modifier in modifiers {
      self
        .call("NotifyKeyboardKeysym", Some((*modifier, true).to_variant()))
        .await;
    }
    let pressed = self.key(keysym).await;
    for modifier in modifiers.iter().rev() {
      self
        .call("NotifyKeyboardKeysym", Some((*modifier, false).to_variant()))
        .await;
    }
    sleep(120).await;
    pressed
  }

  /// How many presses the window has seen, and where the last one was (window coordinates).
  pub fn presses(&self) -> (u32, f64, f64) {
    self.presses.get()
  }

  /// Where the window last saw the pointer.
  pub fn pointer(&self) -> (f64, f64) {
    let (_, x, y) = self.seen.get();
    (x, y)
  }

  /// Waits until the window has seen a motion after `count` motions.
  async fn motion_after(&self, count: u32) -> bool {
    for _ in 0..MOTION_WAIT_MS / 20 {
      if self.seen.get().0 != count {
        return true;
      }
      sleep(20).await;
    }
    false
  }

  /// Finds the pointer in the window: the corner of the screen first (the window is maximised, so the corner is its
  /// own corner), then a step into the window.
  async fn locate(&self) -> bool {
    let before = self.seen.get().0;
    self.relative(-5000.0, -5000.0).await;
    self.relative(300.0, 300.0).await;
    self.motion_after(before).await
  }

  /// Moves the pointer to a point in window coordinates and checks that the window saw it arrive there.
  pub async fn move_to(&self, target: (f64, f64)) -> bool {
    if self.seen.get().0 == 0 && !self.locate().await {
      return false;
    }
    for _ in 0..5 {
      let (count, x, y) = self.seen.get();
      let (dx, dy) = (target.0 - x, target.1 - y);
      if dx.abs() < TOLERANCE && dy.abs() < TOLERANCE {
        return true;
      }
      self.relative(dx, dy).await;
      self.motion_after(count).await;
    }
    false
  }

  /// A left click at a point in window coordinates; `false` when the pointer could not be put there.
  pub async fn click(&self, target: (f64, f64)) -> bool {
    let arrived = self.move_to(target).await;
    sleep(40).await;
    self.button(BUTTON_LEFT, true).await;
    sleep(60).await;
    self.button(BUTTON_LEFT, false).await;
    sleep(150).await;
    arrived
  }

  /// A left drag from one point to another (window coordinates) in steps, the way a hand moves; `false` when the pointer
  /// could not be put at the start.
  pub async fn drag(&self, from: (f64, f64), to: (f64, f64)) -> bool {
    let arrived = self.move_to(from).await;
    sleep(80).await;
    self.button(BUTTON_LEFT, true).await;
    sleep(80).await;
    for step in 1..=6 {
      let t = f64::from(step) / 6.0;
      self
        .move_to((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t))
        .await;
      sleep(40).await;
    }
    self.button(BUTTON_LEFT, false).await;
    sleep(200).await;
    arrived
  }

  /// Presses the left button at one point and moves to another without letting go (the smoke parts that act in the middle
  /// of a drag); `let_go` ends it. `false` when the pointer could not be put at the start.
  pub async fn hold(&self, from: (f64, f64), to: (f64, f64)) -> bool {
    let arrived = self.move_to(from).await;
    sleep(80).await;
    self.button(BUTTON_LEFT, true).await;
    sleep(80).await;
    for step in 1..=6 {
      let t = f64::from(step) / 6.0;
      self
        .move_to((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t))
        .await;
      sleep(40).await;
    }
    arrived
  }

  /// Lets go of the left button.
  pub async fn let_go(&self) {
    self.button(BUTTON_LEFT, false).await;
    sleep(200).await;
  }

  /// A double click: two presses at one point, fast enough for GTK to count them as one.
  pub async fn double_click(&self, target: (f64, f64)) -> bool {
    let arrived = self.move_to(target).await;
    sleep(40).await;
    for _ in 0..2 {
      self.button(BUTTON_LEFT, true).await;
      sleep(30).await;
      self.button(BUTTON_LEFT, false).await;
      sleep(60).await;
    }
    sleep(200).await;
    arrived
  }

  /// A left click on something in a popover. A popover is a surface of its own, so the window sees no motion over it and
  /// `move_to` could not tell where the pointer is: one relative move from the last place the window saw, then the click.
  pub async fn click_in_popup(&self, target: (f64, f64)) {
    let (x, y) = self.pointer();
    self.relative(target.0 - x, target.1 - y).await;
    // The window does not see the pointer over a dialog or a popover, so the place it arrived at is kept as the last
    // known one: the next click in the same dialog starts from there.
    self.seen.set((self.seen.get().0, target.0, target.1));
    sleep(250).await;
    self.button(BUTTON_LEFT, true).await;
    sleep(60).await;
    self.button(BUTTON_LEFT, false).await;
    sleep(200).await;
  }

  /// A right click (the context menu).
  pub async fn right_click(&self, target: (f64, f64)) -> bool {
    let arrived = self.move_to(target).await;
    sleep(40).await;
    self.button(BUTTON_RIGHT, true).await;
    sleep(60).await;
    self.button(BUTTON_RIGHT, false).await;
    sleep(200).await;
    arrived
  }

  /// A right drag (the view pans): press at one point, move to another in steps, let go.
  pub async fn right_drag(&self, from: (f64, f64), to: (f64, f64)) -> bool {
    let arrived = self.move_to(from).await;
    sleep(80).await;
    self.button(BUTTON_RIGHT, true).await;
    sleep(80).await;
    for step in 1..=6 {
      let t = f64::from(step) / 6.0;
      self
        .move_to((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t))
        .await;
      sleep(40).await;
    }
    self.button(BUTTON_RIGHT, false).await;
    sleep(200).await;
    arrived
  }

  /// A click with several keys held (Ctrl and Shift together pick a whole body and toggle it).
  pub async fn click_with_all(&self, target: (f64, f64), modifiers: &[u32]) -> bool {
    for modifier in modifiers {
      self
        .call("NotifyKeyboardKeysym", Some((*modifier, true).to_variant()))
        .await;
    }
    sleep(150).await;
    let arrived = self.click(target).await;
    for modifier in modifiers.iter().rev() {
      self
        .call("NotifyKeyboardKeysym", Some((*modifier, false).to_variant()))
        .await;
    }
    sleep(80).await;
    arrived
  }

  /// A click with a key held (Ctrl is 0xffe3).
  pub async fn click_with(&self, target: (f64, f64), modifier: u32) -> bool {
    self
      .call("NotifyKeyboardKeysym", Some((modifier, true).to_variant()))
      .await;
    // The compositor tells the window about the modifier asynchronously; a press right behind it would not see it.
    sleep(150).await;
    let arrived = self.click(target).await;
    self
      .call("NotifyKeyboardKeysym", Some((modifier, false).to_variant()))
      .await;
    sleep(80).await;
    arrived
  }
}

fn watch_pointer(shell: &Shell) -> (Seen, Seen) {
  let seen: Seen = Rc::default();
  let presses: Seen = Rc::default();
  // A legacy controller only looks: a gesture in the capture phase would claim the press and starve the widgets below.
  let legacy = gtk::EventControllerLegacy::new();
  legacy.set_propagation_phase(gtk::PropagationPhase::Capture);
  legacy.connect_event({
    let presses = Rc::clone(&presses);
    move |_, event| {
      if event.event_type() == gtk::gdk::EventType::ButtonPress {
        let (x, y) = event.position().unwrap_or_default();
        presses.set((presses.get().0 + 1, x, y));
      }
      glib::Propagation::Proceed
    }
  });
  shell.window.add_controller(legacy);
  let motion = gtk::EventControllerMotion::new();
  motion.set_propagation_phase(gtk::PropagationPhase::Capture);
  let record = {
    let seen = Rc::clone(&seen);
    move |x: f64, y: f64| seen.set((seen.get().0 + 1, x, y))
  };
  motion.connect_motion({
    let record = record.clone();
    move |_, x, y| record(x, y)
  });
  motion.connect_enter(move |_, x, y| record(x, y));
  shell.window.add_controller(motion);
  (seen, presses)
}

/// A point of `widget` (in its own coordinates) in the coordinates of the window.
pub fn in_window(shell: &Shell, widget: &gtk::Widget, at: (f64, f64)) -> Option<(f64, f64)> {
  let point = widget.compute_point(&shell.window, &graphene::Point::new(at.0 as f32, at.1 as f32))?;
  Some((f64::from(point.x()), f64::from(point.y())))
}

/// The centre of a widget, in window coordinates.
pub fn centre(shell: &Shell, widget: &gtk::Widget) -> Option<(f64, f64)> {
  in_window(
    shell,
    widget,
    (f64::from(widget.width()) / 2.0, f64::from(widget.height()) / 2.0),
  )
}

/// The first mapped widget below `root` that the test accepts.
pub fn find(root: &gtk::Widget, accept: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
  if root.is_mapped() && accept(root) {
    return Some(root.clone());
  }
  let mut child = root.first_child();
  while let Some(widget) = child {
    if let Some(found) = find(&widget, accept) {
      return Some(found);
    }
    child = widget.next_sibling();
  }
  None
}

/// The mapped button with this label.
pub fn button_labelled(shell: &Shell, label: &str) -> Option<gtk::Widget> {
  find(shell.window.upcast_ref(), &|widget| {
    widget
      .downcast_ref::<gtk::Button>()
      .is_some_and(|button| button.label().is_some_and(|text| text == label))
  })
}

/// The 3D view.
pub fn viewport_area(shell: &Shell) -> Option<gtk::Widget> {
  find(shell.window.upcast_ref(), &|widget| widget.is::<gtk::GLArea>())
}

/// What the window finds under a point (its type and, for a button, its label): the widget that gets a click there.
pub fn widget_at(shell: &Shell, at: (f64, f64)) -> String {
  let Some(widget) = shell.window.pick(at.0, at.1, gtk::PickFlags::DEFAULT) else {
    return "nothing".into();
  };
  let mut chain = Vec::new();
  let mut next = Some(widget);
  while let Some(item) = next.filter(|_| chain.len() < 4) {
    let name = item.widget_name();
    chain.push(format!("{}#{name}", item.type_().name()));
    next = item.parent();
  }
  chain.join(" < ")
}

/// Counts the button presses and releases that reach `widget` (capture phase, so before its own gestures), without
/// taking part in them.
pub fn count_buttons(widget: &impl IsA<gtk::Widget>) -> Rc<Cell<(u32, u32)>> {
  let counts: Rc<Cell<(u32, u32)>> = Rc::default();
  let legacy = gtk::EventControllerLegacy::new();
  legacy.set_propagation_phase(gtk::PropagationPhase::Capture);
  legacy.connect_event({
    let counts = Rc::clone(&counts);
    move |_, event| {
      let (down, up) = counts.get();
      match event.event_type() {
        gtk::gdk::EventType::ButtonPress => counts.set((down + 1, up)),
        gtk::gdk::EventType::ButtonRelease => counts.set((down, up + 1)),
        _ => {}
      }
      glib::Propagation::Proceed
    }
  });
  widget.add_controller(legacy);
  counts
}

/// Whether a mapped widget with this style class is on the screen (the sketch palette bar, for example).
pub fn class_mapped(shell: &Shell, class: &str) -> bool {
  find(shell.window.upcast_ref(), &|widget| widget.has_css_class(class)).is_some()
}

/// The first mapped widget with this style class (a timeline chip, for example).
pub fn with_class(shell: &Shell, class: &str) -> Option<gtk::Widget> {
  find(shell.window.upcast_ref(), &|widget| widget.has_css_class(class))
}

/// Whether the last frame holds something of the widget with this style class: its own paintable renders to a node
/// (a widget that is mapped and placed but was drawn as nothing gives none). The check for a bar that is "there" but
/// not painted.
pub fn painted(shell: &Shell, class: &str) -> bool {
  let Some(widget) = with_class(shell, class) else {
    return false;
  };
  let (width, height) = (f64::from(widget.width()), f64::from(widget.height()));
  let snapshot = gtk::Snapshot::new();
  gtk::WidgetPaintable::new(Some(&widget)).snapshot(&snapshot, width, height);
  snapshot.to_node().is_some()
}

/// The share (0.0 to 1.0) of the pixels of the widget with this style class that are dark, as the window's renderer
/// draws them. The Create/Edit bar is a dark card on the light viewport, so a bar that is placed but skipped by a frame
/// (its own paintable still renders) shows as almost no dark pixel. `None` when there is no such widget or no renderer.
pub fn dark_share(shell: &Shell, class: &str) -> Option<f64> {
  let widget = with_class(shell, class)?;
  let bounds = widget.compute_bounds(&shell.window)?;
  let snapshot = gtk::Snapshot::new();
  gtk::WidgetPaintable::new(Some(&shell.window)).snapshot(
    &snapshot,
    f64::from(shell.window.width()),
    f64::from(shell.window.height()),
  );
  let node = snapshot.to_node()?;
  let renderer = shell.window.native()?.renderer()?;
  let texture = renderer.render_texture(node, Some(&bounds));
  let (width, height) = (texture.width() as usize, texture.height() as usize);
  let mut downloader = gtk::gdk::TextureDownloader::new(&texture);
  downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
  let (bytes, stride) = downloader.download_bytes();
  let (mut dark, mut total) = (0usize, 0usize);
  for row in bytes.chunks(stride).take(height) {
    for pixel in row.as_chunks::<4>().0.iter().take(width) {
      total += 1;
      if pixel[..3].iter().all(|value| *value < 110) {
        dark += 1;
      }
    }
  }
  (total > 0).then_some(dark as f64 / total as f64)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn real_input_asked_for_but_not_guarded_is_refused_not_skipped() {
    assert_eq!(decide(false, false, false), Mode::Skipped);
    assert_eq!(decide(false, true, true), Mode::Skipped);
    assert_eq!(decide(true, true, true), Mode::Real);
    assert_eq!(decide(true, false, true), Mode::Refused);
    assert_eq!(decide(true, true, false), Mode::Refused);
    assert_eq!(decide(true, false, false), Mode::Refused);
  }
}
