//! The state of the handles of the open dialog (FR-26), without GTK: the host that owns them, the handles it described last,
//! the one under the pointer and the drag in progress. `handle_view.rs` connects it to the widget; the rules that matter
//! (a new host ends a running drag, Escape or a cancelled sequence puts the press-time text back, the exact drag mapping)
//! are here so that they can be tested.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use glam::{Vec2, Vec3};

use super::camera::Camera;
use super::handles::{
  HandleId, HandleModel, HandleShape, HandleUnit, ScreenHandle, drag_along, line_parameter, ring_step, snap, snap_step,
};

/// What owns the handles: the dialog of an operation.
pub trait HandleHost {
  /// The handles as the dialog's values say now (called again after every change of the dialog).
  fn handles(&self) -> Vec<HandleModel>;
  /// A drag wants the handle to have `value` (world units; already snapped).
  fn set_value(&self, id: HandleId, value: f64);
  /// The text of the field the handle drives, to put back when a drag is cancelled.
  fn field_text(&self, id: HandleId) -> Option<String>;
  /// Puts back the text `field_text` gave.
  fn restore_text(&self, id: HandleId, text: &str);
}

/// A drag in progress.
struct Drag {
  id: HandleId,
  unit: HandleUnit,
  /// The value at the press, and the pointer at the last step.
  start: f64,
  last: Vec2,
  /// The handle as it was seen at the press: a ring is measured about the centre it had then.
  screen: ScreenHandle,
  /// The angle turned so far (a ring).
  turned: f64,
  /// The camera of the press and, for an arrow, its line with the place on it that the press grabbed.
  camera: Camera,
  line: Option<(Vec3, Vec3, f64)>,
  /// The field text at the press.
  text: Option<String>,
}

/// The handles of the open dialog.
#[derive(Default)]
pub struct HandleCore {
  host: RefCell<Option<Rc<dyn HandleHost>>>,
  models: RefCell<Vec<HandleModel>>,
  hover: Cell<Option<HandleId>>,
  drag: RefCell<Option<Drag>>,
}

impl HandleCore {
  pub fn host(&self) -> Option<Rc<dyn HandleHost>> {
    self.host.borrow().clone()
  }

  pub fn hover(&self) -> Option<HandleId> {
    self.hover.get()
  }

  pub fn set_hover(&self, id: Option<HandleId>) -> bool {
    self.hover.replace(id) != id
  }

  pub fn models(&self) -> Vec<HandleModel> {
    self.models.borrow().clone()
  }

  pub fn model(&self, id: HandleId) -> Option<HandleModel> {
    self.models.borrow().iter().find(|model| model.id == id).cloned()
  }

  pub fn dragging(&self) -> Option<HandleId> {
    self.drag.borrow().as_ref().map(|drag| drag.id)
  }

  /// A dialog's handles replace the old ones: a drag of the old dialog ends and its hover goes.
  pub fn install(&self, host: Rc<dyn HandleHost>) {
    self.abort();
    self.hover.set(None);
    *self.host.borrow_mut() = Some(host);
  }

  /// Takes `host` back (not a newer one); `true` when it was the current one.
  pub fn remove(&self, host: &Rc<dyn HandleHost>) -> bool {
    let same = self.host.borrow().as_ref().is_some_and(|held| Rc::ptr_eq(held, host));
    if same {
      self.abort();
      *self.host.borrow_mut() = None;
      self.models.borrow_mut().clear();
      self.hover.set(None);
    }
    same
  }

  /// Asks the host again; whether there is any handle.
  pub fn refresh(&self) -> bool {
    let models = self.host().map(|host| host.handles()).unwrap_or_default();
    let any = !models.is_empty();
    *self.models.borrow_mut() = models;
    any
  }

  /// A drag of `model`, seen as `screen` through `camera`, starts with the pointer at `at`.
  pub fn begin(&self, (model, screen): (&HandleModel, ScreenHandle), camera: Camera, at: Vec2) {
    let line = match model.shape {
      HandleShape::Arrow { origin, direction } => {
        line_parameter(origin, direction, &camera.ray(at)).map(|grab| (origin, direction, grab))
      }
      HandleShape::Ring { .. } => None,
    };
    let text = self.host().and_then(|host| host.field_text(model.id));
    *self.drag.borrow_mut() = Some(Drag {
      id: model.id,
      unit: model.unit,
      start: model.value,
      last: at,
      screen,
      turned: 0.0,
      camera,
      line,
      text,
    });
  }

  /// The unsnapped value for a pointer at `at`.
  fn value_at(&self, at: Vec2) -> Option<(HandleId, HandleUnit, f64)> {
    let mut slot = self.drag.borrow_mut();
    let drag = slot.as_mut()?;
    let value = match (&drag.screen, drag.line) {
      (ScreenHandle::Arrow(_), Some((origin, direction, grab))) => {
        drag_along((origin, direction), (drag.start, grab), &drag.camera.ray(at))?
      }
      (ScreenHandle::Ring(ring), _) => {
        drag.turned += ring_step(ring.center, (drag.last, at), ring.counter_clockwise);
        drag.start + drag.turned
      }
      _ => return None,
    };
    drag.last = at;
    Some((drag.id, drag.unit, value))
  }

  /// The pointer is at `at` during a drag (`fine`: Ctrl is down): the host gets the snapped value.
  pub fn drag_to(&self, at: Vec2, fine: bool, precision_mm: f64) {
    let Some((id, unit, raw)) = self.value_at(at) else {
      return;
    };
    if let Some(host) = self.host() {
      host.set_value(id, snap(raw, snap_step(unit, precision_mm, fine)));
    }
  }

  /// The button went up: the drag is over and the value stays. `true` when there was a drag.
  pub fn release(&self) -> bool {
    self.drag.borrow_mut().take().is_some()
  }

  /// Escape, a cancelled sequence, a new dialog: the drag is over and the field has the text it had at the press.
  pub fn abort(&self) -> bool {
    let Some(drag) = self.drag.borrow_mut().take() else {
      return false;
    };
    if let (Some(host), Some(text)) = (self.host(), drag.text) {
      host.restore_text(drag.id, &text);
    }
    true
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::handles::{HandleView, place};

  /// A host that keeps one field.
  struct Fake {
    text: RefCell<String>,
    model: HandleModel,
  }

  impl HandleHost for Fake {
    fn handles(&self) -> Vec<HandleModel> {
      vec![self.model.clone()]
    }

    fn set_value(&self, _: HandleId, value: f64) {
      *self.text.borrow_mut() = format!("{value}");
    }

    fn field_text(&self, _: HandleId) -> Option<String> {
      Some(self.text.borrow().clone())
    }

    fn restore_text(&self, _: HandleId, text: &str) {
      *self.text.borrow_mut() = text.to_string();
    }
  }

  fn fake() -> Rc<Fake> {
    Rc::new(Fake {
      text: RefCell::new("10".to_string()),
      model: HandleModel {
        id: "d",
        shape: HandleShape::Arrow {
          origin: Vec3::ZERO,
          direction: Vec3::X,
        },
        unit: HandleUnit::Length,
        value: 10.0,
        locked: None,
      },
    })
  }

  fn started(core: &HandleCore, host: &Rc<Fake>) -> Vec2 {
    let camera = Camera::default();
    let project = camera.projector(None);
    let view = HandleView {
      project: &project,
      pixel_size: &|_| camera.pixel_size(),
      view_direction: &|_| Vec3::NEG_Z,
    };
    let screen = place(&host.model, &view).unwrap();
    let at = camera.project(Vec3::X * 10.0, None).unwrap();
    core.begin((&host.model, screen), camera, at);
    at
  }

  #[test]
  fn a_cancelled_drag_puts_the_press_time_text_back() {
    let (core, host) = (HandleCore::default(), fake());
    let as_host: Rc<dyn HandleHost> = host.clone();
    core.install(as_host);
    let at = started(&core, &host);
    core.drag_to(at + Vec2::new(40.0, 0.0), false, 0.5);
    assert_ne!(*host.text.borrow(), "10", "the drag wrote");
    assert!(core.abort());
    assert_eq!(*host.text.borrow(), "10");
    assert_eq!(core.dragging(), None);
    core.drag_to(at, false, 0.5);
    assert_eq!(*host.text.borrow(), "10", "no drag, no write");
    assert!(!core.abort(), "nothing left to cancel");
  }

  #[test]
  fn a_release_keeps_the_value() {
    let (core, host) = (HandleCore::default(), fake());
    let as_host: Rc<dyn HandleHost> = host.clone();
    core.install(as_host);
    let at = started(&core, &host);
    core.drag_to(at + Vec2::new(40.0, 0.0), false, 0.5);
    let written = host.text.borrow().clone();
    assert!(core.release());
    assert_eq!(*host.text.borrow(), written);
    assert!(!core.release());
  }

  #[test]
  fn a_new_dialog_ends_the_drag_of_the_old_one_and_its_hover() {
    let (core, host) = (HandleCore::default(), fake());
    let as_host: Rc<dyn HandleHost> = host.clone();
    core.install(Rc::clone(&as_host));
    core.set_hover(Some("d"));
    let at = started(&core, &host);
    core.drag_to(at + Vec2::new(40.0, 0.0), false, 0.5);
    let second: Rc<dyn HandleHost> = fake();
    core.install(Rc::clone(&second));
    assert_eq!(core.dragging(), None);
    assert_eq!(core.hover(), None);
    assert_eq!(*host.text.borrow(), "10", "the old dialog's field got its text back");
    // The old dialog closing afterwards leaves the new one's handles.
    assert!(!core.remove(&as_host));
    assert!(core.host().is_some());
    assert!(core.remove(&second));
  }
}
