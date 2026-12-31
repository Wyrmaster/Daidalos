//! Hover feedback while the plane of a new sketch is chosen (FR-29): the origin plane square or the planar face under the
//! pointer lights up (a filled surface with a bold outline) and the viewport says what it is. Only what can carry a
//! sketch lights up, and the rule is the one a click follows (`Viewport::click_at`): a face under the pointer is the
//! pick, a quad is the pick where no face is.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use daidalos_model::document::{BodyId, Document, OriginPlane};
use glam::Vec2;

use super::origin::OriginPick;
use super::selection::SelectionItem;
use super::widget::Viewport;

/// What the plane choice shows.
#[derive(Default)]
pub(super) struct PlaneChoice {
  on: Cell<bool>,
  /// The lit face and its edges, drawn as its outline.
  face: Cell<Option<SelectionItem>>,
  outline: RefCell<Vec<SelectionItem>>,
  /// Which faces can carry a sketch, asked of the kernel once per model (`is_planar`).
  planar: RefCell<PlanarCache>,
}

/// Planarity answers for one model. The model is kept as a `Weak`, so its allocation stays reserved while the cache holds it
/// and a new model can never have the address of the old one (no ABA); `Weak::ptr_eq` tells whether it is the same.
struct PlanarCache<M = daidalos_model::rebuild::Model> {
  model: std::sync::Weak<M>,
  faces: HashMap<(BodyId, u32), bool>,
}

impl<M> Default for PlanarCache<M> {
  fn default() -> Self {
    Self {
      model: std::sync::Weak::new(),
      faces: HashMap::new(),
    }
  }
}

impl<M> PlanarCache<M> {
  /// Forgets the answers when `model` is not the one they were asked for.
  fn follow(&mut self, model: &std::sync::Arc<M>) {
    let current = std::sync::Arc::downgrade(model);
    if !self.model.ptr_eq(&current) {
      self.model = current;
      self.faces.clear();
    }
  }
}

/// What lights up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lit {
  Face(SelectionItem),
  Plane(OriginPlane),
}

/// What a click at the pointer would choose: the face the pick found when it can carry a sketch (a curved face lights
/// nothing, and nothing is behind it), else the quad when the pick found nothing.
pub(super) fn lit(
  item: Option<SelectionItem>,
  planar: impl Fn(&SelectionItem) -> bool,
  quad: Option<OriginPlane>,
) -> Option<Lit> {
  match item {
    Some(face @ SelectionItem::Face { .. }) => planar(&face).then_some(Lit::Face(face)),
    Some(_) => None,
    None => quad.map(Lit::Plane),
  }
}

/// The name the viewport says for an origin plane.
pub fn plane_name(plane: OriginPlane) -> &'static str {
  match plane {
    OriginPlane::Xy => "XY plane",
    OriginPlane::Xz => "XZ plane",
    OriginPlane::Yz => "YZ plane",
  }
}

/// The name of a face of the body `body`.
pub fn face_name(body: &str) -> String {
  format!("Face of {body}")
}

impl Viewport {
  /// A new sketch waits for its plane (`true`), or does not any more.
  pub fn set_plane_choice(&self, on: bool) {
    if self.plane_choice.on.replace(on) != on && !on {
      self.light(None);
    }
  }

  pub(super) fn choosing_plane(&self) -> bool {
    self.plane_choice.on.get()
  }

  /// The edges of the lit face (empty when no face is lit).
  pub fn plane_choice_outline(&self) -> Vec<SelectionItem> {
    self.plane_choice.outline.borrow().clone()
  }

  /// Hover while the plane is chosen: lights what a click at `at` would choose; `None` (the pointer left) lights nothing.
  pub(super) fn hover_plane_choice(&self, at: Option<Vec2>) {
    let item = at.and_then(|at| self.item_at(at, false));
    let quad = at.filter(|_| item.is_none()).and_then(|at| self.origin_plane_at(at));
    self.light(lit(item, |face| self.is_planar(face), quad));
  }

  /// Whether a face can carry a sketch.
  fn is_planar(&self, face: &SelectionItem) -> bool {
    let SelectionItem::Face { body, index } = *face else {
      return false;
    };
    let Some(model) = self.state.borrow().model.clone() else {
      return false;
    };
    let mut cache = self.plane_choice.planar.borrow_mut();
    cache.follow(&model);
    *cache
      .faces
      .entry((body, index))
      .or_insert_with(|| model.face_plane(body, index as usize).is_some())
  }

  /// Lights `what` and nothing else: the quad, or the face with its outline.
  fn light(&self, what: Option<Lit>) {
    let plane = match what {
      Some(Lit::Plane(plane)) => Some(OriginPick::Plane(plane)),
      _ => None,
    };
    let face = match what {
      Some(Lit::Face(face)) => Some(face),
      _ => None,
    };
    self.set_origin_hover(plane);
    self.selection().set_hover(face);
    if self.plane_choice.face.replace(face) != face {
      let outline = face.and_then(|face| self.edges_of_face(&face).ok()).unwrap_or_default();
      *self.plane_choice.outline.borrow_mut() = outline;
      self.queue_render();
    }
  }

  /// The name of what is lit while a plane is chosen: 'XY plane', 'Face of Body 1'.
  pub fn plane_choice_name(&self, document: &Document) -> Option<String> {
    if !self.choosing_plane() {
      return None;
    }
    match (self.options().origin_hover, self.selection().hover()) {
      (Some(OriginPick::Plane(plane)), _) => Some(plane_name(plane).to_string()),
      (_, Some(SelectionItem::Face { body, .. })) => {
        let name = document
          .body(body)
          .map_or_else(|| format!("body {body}"), |body| body.name.clone());
        Some(face_name(&name))
      }
      _ => None,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::document::BodyId;

  fn face() -> SelectionItem {
    SelectionItem::Face {
      body: BodyId(1),
      index: 2,
    }
  }

  #[test]
  fn the_planar_cache_is_dropped_for_a_new_model_even_when_it_has_the_address_of_a_freed_one() {
    let mut cache = PlanarCache::<u32>::default();
    let first = std::sync::Arc::new(1);
    cache.follow(&first);
    cache.faces.insert((BodyId(1), 0), true);
    cache.follow(&first);
    assert_eq!(cache.faces.len(), 1, "the same model keeps its answers");
    let second = std::sync::Arc::new(1);
    cache.follow(&second);
    assert!(cache.faces.is_empty(), "another model starts empty");
    let old = std::sync::Arc::as_ptr(&second);
    cache.faces.insert((BodyId(1), 0), true);
    drop(second);
    // The cache's weak reference keeps the allocation reserved, so no new model can be placed at the old address.
    let third = std::sync::Arc::new(1);
    assert_ne!(std::sync::Arc::as_ptr(&third), old);
    cache.follow(&third);
    assert!(cache.faces.is_empty());
  }

  #[test]
  fn a_planar_face_lights_up_and_hides_the_quad_behind_it() {
    assert_eq!(
      lit(Some(face()), |_| true, Some(OriginPlane::Xy)),
      Some(Lit::Face(face()))
    );
  }

  #[test]
  fn a_curved_face_lights_nothing_not_even_the_quad_behind_it() {
    assert_eq!(lit(Some(face()), |_| false, Some(OriginPlane::Xy)), None);
  }

  #[test]
  fn a_quad_lights_up_where_no_face_is() {
    assert_eq!(
      lit(None, |_| true, Some(OriginPlane::Xz)),
      Some(Lit::Plane(OriginPlane::Xz))
    );
    assert_eq!(lit(None, |_| true, None), None);
  }

  #[test]
  fn an_edge_or_a_corner_is_no_plane() {
    let edge = SelectionItem::Edge {
      body: BodyId(1),
      index: 0,
    };
    assert_eq!(lit(Some(edge), |_| true, Some(OriginPlane::Xy)), None);
  }

  #[test]
  fn the_names_are_the_ones_of_the_buttons_and_the_browser() {
    assert_eq!(plane_name(OriginPlane::Xy), "XY plane");
    assert_eq!(plane_name(OriginPlane::Xz), "XZ plane");
    assert_eq!(plane_name(OriginPlane::Yz), "YZ plane");
    assert_eq!(face_name("Body 1"), "Face of Body 1");
  }
}
