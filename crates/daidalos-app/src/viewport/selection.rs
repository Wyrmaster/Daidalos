//! What is selected and hovered in the viewport, as plain data (no GL, no GTK): the items, the click rules (replace,
//! toggle, add), the pick filter, a store that tells observers about changes, and the re-targeting of a selection when
//! a body is tessellated again after a rebuild. The browser and properties panels (T-32) and the tools (T-34 and
//! later) observe the `SelectionStore`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use daidalos_model::document::BodyId;
use glam::Vec3;

use super::geometry::{BodyGeometry, Mark};

/// One selectable thing. Faces, edges and vertices are addressed by body and index: the face and edge indices are the
/// kernel's (`face_infos`, `edge_infos`), the vertex index is the position in `BodyGeometry::points` (the kernel has
/// no vertex list; the corner points of the edges are the vertices).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectionItem {
  Body(BodyId),
  Face {
    body: BodyId,
    index: u32,
  },
  Edge {
    body: BodyId,
    index: u32,
  },
  Vertex {
    body: BodyId,
    index: u32,
  },
  /// An element of a sketch (ids are the sketch step and the element in it).
  SketchElement {
    sketch: u64,
    element: u64,
  },
  /// A closed region of a sketch that a feature can use (T-37, AC-3.9): the sketch step and the profile id the profile
  /// finder gave it (`ProfileId::value`, the same one `ProfileRef` stores).
  Profile {
    sketch: u64,
    profile: u64,
  },
  /// A whole sketch (the step id): picked in the browser or the timeline, or by a click on its edge in a form that takes
  /// profiles; a form field expands it to the sketch's closed profiles.
  Sketch {
    sketch: u64,
  },
}

/// The kind of a selection item (what a properties panel or a tool asks for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
  Body,
  Face,
  Edge,
  Vertex,
  SketchElement,
  Profile,
  Sketch,
}

impl SelectionItem {
  pub fn kind(&self) -> ItemKind {
    match self {
      Self::Body(_) => ItemKind::Body,
      Self::Face { .. } => ItemKind::Face,
      Self::Edge { .. } => ItemKind::Edge,
      Self::Vertex { .. } => ItemKind::Vertex,
      Self::SketchElement { .. } => ItemKind::SketchElement,
      Self::Profile { .. } => ItemKind::Profile,
      Self::Sketch { .. } => ItemKind::Sketch,
    }
  }

  /// The sketch step the item belongs to (a sketch, one of its elements or one of its profiles).
  pub fn sketch(&self) -> Option<u64> {
    match self {
      Self::SketchElement { sketch, .. } | Self::Profile { sketch, .. } | Self::Sketch { sketch } => Some(*sketch),
      _ => None,
    }
  }

  /// The body the item belongs to (none for a sketch element or a profile).
  pub fn body(&self) -> Option<BodyId> {
    match self {
      Self::Body(body) | Self::Face { body, .. } | Self::Edge { body, .. } | Self::Vertex { body, .. } => Some(*body),
      Self::SketchElement { .. } | Self::Profile { .. } | Self::Sketch { .. } => None,
    }
  }
}

/// What a click does with the current selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickMode {
  /// A plain click: the item becomes the selection; a click on nothing clears it.
  Replace,
  /// Ctrl: the item is added when missing and removed when present; a click on nothing changes nothing.
  Toggle,
  /// Shift: the item is added; a click on nothing changes nothing.
  Add,
}

impl ClickMode {
  /// The mode for the modifier keys of a click.
  pub fn from_modifiers(ctrl: bool, shift: bool) -> Self {
    match (ctrl, shift) {
      (true, _) => Self::Toggle,
      (false, true) => Self::Add,
      (false, false) => Self::Replace,
    }
  }
}

/// What a click picks (the "select through" rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PickFilter {
  /// A vertex when one is within a few pixels, else an edge within a few pixels, else the face.
  #[default]
  Smart,
  Faces,
  Edges,
  Vertices,
  /// Any hit selects the whole body.
  Bodies,
  /// The closed regions of the finished sketches (a click inside one selects that profile).
  Profiles,
}

impl PickFilter {
  pub const ALL: [Self; 6] = [
    Self::Smart,
    Self::Faces,
    Self::Edges,
    Self::Vertices,
    Self::Bodies,
    Self::Profiles,
  ];

  pub fn as_str(self) -> &'static str {
    match self {
      Self::Smart => "smart",
      Self::Faces => "faces",
      Self::Edges => "edges",
      Self::Vertices => "vertices",
      Self::Bodies => "bodies",
      Self::Profiles => "profiles",
    }
  }

  pub fn parse(text: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|filter| filter.as_str() == text)
  }

  pub fn label(self) -> &'static str {
    match self {
      Self::Smart => "Smart",
      Self::Faces => "Faces",
      Self::Edges => "Edges",
      Self::Vertices => "Vertices",
      Self::Bodies => "Bodies",
      Self::Profiles => "Profiles",
    }
  }
}

/// The selected items in the order they were selected, without duplicates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
  items: Vec<SelectionItem>,
}

impl Selection {
  pub fn items(&self) -> &[SelectionItem] {
    &self.items
  }

  pub fn len(&self) -> usize {
    self.items.len()
  }

  pub fn is_empty(&self) -> bool {
    self.items.is_empty()
  }

  pub fn contains(&self, item: &SelectionItem) -> bool {
    self.items.contains(item)
  }

  /// Empties the selection; returns whether it changed.
  pub fn clear(&mut self) -> bool {
    let changed = !self.items.is_empty();
    self.items.clear();
    changed
  }

  /// Makes `item` the only selected item; returns whether the selection changed.
  pub fn replace(&mut self, item: SelectionItem) -> bool {
    if self.items == [item] {
      return false;
    }
    self.items = vec![item];
    true
  }

  /// Adds `item` at the end; returns false when it was selected already.
  pub fn add(&mut self, item: SelectionItem) -> bool {
    if self.contains(&item) {
      return false;
    }
    self.items.push(item);
    true
  }

  /// Removes `item` when selected, adds it otherwise.
  pub fn toggle(&mut self, item: SelectionItem) -> bool {
    match self.items.iter().position(|selected| *selected == item) {
      Some(position) => {
        self.items.remove(position);
      }
      None => self.items.push(item),
    }
    true
  }

  /// Applies a click on `item` (`None` is empty space); returns whether the selection changed.
  pub fn click(&mut self, mode: ClickMode, item: Option<SelectionItem>) -> bool {
    match (mode, item) {
      (ClickMode::Replace, None) => self.clear(),
      (ClickMode::Replace, Some(item)) => self.replace(item),
      (ClickMode::Toggle, Some(item)) => self.toggle(item),
      (ClickMode::Add, Some(item)) => self.add(item),
      (_, None) => false,
    }
  }

  /// Replaces the selection with `items` (duplicates dropped); returns whether it changed.
  pub fn set(&mut self, items: impl IntoIterator<Item = SelectionItem>) -> bool {
    let mut next = Selection::default();
    items.into_iter().for_each(|item| {
      next.add(item);
    });
    let changed = next != *self;
    *self = next;
    changed
  }

  /// Drops the items whose body is not `keep`; returns whether anything was dropped.
  pub fn retain_bodies(&mut self, keep: impl Fn(BodyId) -> bool) -> bool {
    let before = self.items.len();
    self.items.retain(|item| item.body().is_none_or(&keep));
    self.items.len() != before
  }

  /// Drops the sketches, sketch elements and profiles whose sketch is not `keep`; returns whether anything was dropped.
  pub fn retain_sketches(&mut self, keep: impl Fn(u64) -> bool) -> bool {
    let before = self.items.len();
    self.items.retain(|item| item.sketch().is_none_or(&keep));
    self.items.len() != before
  }

  /// The body was tessellated again: faces, edges and vertices of it are looked up in the new geometry by place and
  /// size. What cannot be found any more is dropped. Returns whether the selection changed.
  pub fn retarget(&mut self, body: BodyId, old: &BodyGeometry, new: &BodyGeometry) -> bool {
    if same_topology(old, new) {
      return false;
    }
    let tolerance = TOLERANCE_ABSOLUTE + TOLERANCE_RELATIVE * new.bounds.radius();
    let mut next = Selection::default();
    for item in &self.items {
      if let Some(moved) = retarget_item(item, body, (old, new), tolerance) {
        next.add(moved);
      }
    }
    std::mem::replace(&mut self.items, next.items) != self.items
  }
}

/// Where `item` is in the new geometry of `body`; items of other bodies stay as they are.
fn retarget_item(
  item: &SelectionItem,
  body: BodyId,
  (old, new): (&BodyGeometry, &BodyGeometry),
  tolerance: f32,
) -> Option<SelectionItem> {
  match *item {
    SelectionItem::Face { body: b, index } if b == body => {
      find_mark(&old.face_marks, &new.face_marks, index, tolerance).map(|index| SelectionItem::Face { body, index })
    }
    SelectionItem::Edge { body: b, index } if b == body => {
      find_mark(&old.edge_marks, &new.edge_marks, index, tolerance).map(|index| SelectionItem::Edge { body, index })
    }
    SelectionItem::Vertex { body: b, index } if b == body => {
      find_point(&old.points, &new.points, index, tolerance).map(|index| SelectionItem::Vertex { body, index })
    }
    other => Some(other),
  }
}

/// Faces and edges count as the same after a rebuild when their centres are this close (mm, plus a share of the size of
/// the body) and their sizes agree within `SIZE_AGREEMENT`.
pub const TOLERANCE_ABSOLUTE: f32 = 0.01;
pub const TOLERANCE_RELATIVE: f32 = 1e-4;
pub const SIZE_AGREEMENT: f32 = 0.02;

/// The same kernel shape tessellated again (another mesh preset): every index still names the same face, edge and corner.
fn same_topology(old: &BodyGeometry, new: &BodyGeometry) -> bool {
  old.shape != 0
    && old.shape == new.shape
    && old.face_marks.len() == new.face_marks.len()
    && old.edge_marks.len() == new.edge_marks.len()
    && old.points.len() == new.points.len()
}

/// Flat faces must face the same way: a thin wall's other side lies within the tolerance but looks the opposite way.
const SAME_DIRECTION: f32 = 0.99;

fn same_orientation(a: &Mark, b: &Mark) -> bool {
  let kinds = a.kind.is_none() || b.kind.is_none() || a.kind == b.kind;
  let normals = match (a.normal, b.normal) {
    (Some(x), Some(y)) => Vec3::from_array(x).dot(Vec3::from_array(y)) >= SAME_DIRECTION,
    _ => true,
  };
  kinds && normals
}

fn same_place(a: &Mark, b: &Mark, tolerance: f32) -> Option<f32> {
  let distance = Vec3::from_array(a.center).distance(Vec3::from_array(b.center));
  let size_ok = (a.size - b.size).abs() <= SIZE_AGREEMENT * a.size.abs().max(b.size.abs()) + 1e-6;
  (distance <= tolerance && size_ok && same_orientation(a, b)).then_some(distance)
}

/// The index in `new` of the face or edge that `old[index]` became: the nearest one at the same place and size.
fn find_mark(old: &[Mark], new: &[Mark], index: u32, tolerance: f32) -> Option<u32> {
  let wanted = old.get(index as usize)?;
  new
    .iter()
    .enumerate()
    .filter_map(|(at, mark)| same_place(wanted, mark, tolerance).map(|distance| (at, distance)))
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map(|(at, _)| at as u32)
}

/// The index in `new` of the vertex that `old[index]` became.
fn find_point(old: &[[f32; 3]], new: &[[f32; 3]], index: u32, tolerance: f32) -> Option<u32> {
  let wanted = Vec3::from_array(*old.get(index as usize)?);
  new
    .iter()
    .enumerate()
    .map(|(at, point)| (at, wanted.distance(Vec3::from_array(*point))))
    .filter(|(_, distance)| *distance <= tolerance)
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map(|(at, _)| at as u32)
}

/// What changed in a `SelectionStore`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionEvent {
  /// The selected items changed.
  Selection,
  /// The hovered item changed.
  Hover,
}

/// Handle of an observer, for `SelectionStore::disconnect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObserverId(u64);

type Observer = Rc<dyn Fn(&SelectionStore, SelectionEvent)>;

/// The selection and the hovered item of a viewport, with change notification. Observers are called after the change
/// is made and may read or change the store themselves. Single threaded (the UI thread).
#[derive(Default)]
pub struct SelectionStore {
  selection: RefCell<Selection>,
  hover: Cell<Option<SelectionItem>>,
  observers: RefCell<Vec<(ObserverId, Observer)>>,
  next_observer: Cell<u64>,
  retargeting: Cell<bool>,
}

impl SelectionStore {
  pub fn new() -> Rc<Self> {
    Rc::default()
  }

  /// A copy of the selected items, in the order of selection.
  pub fn items(&self) -> Vec<SelectionItem> {
    self.selection.borrow().items().to_vec()
  }

  pub fn len(&self) -> usize {
    self.selection.borrow().len()
  }

  pub fn is_empty(&self) -> bool {
    self.selection.borrow().is_empty()
  }

  pub fn is_selected(&self, item: &SelectionItem) -> bool {
    self.selection.borrow().contains(item)
  }

  pub fn hover(&self) -> Option<SelectionItem> {
    self.hover.get()
  }

  /// Calls `observer` for every change from now on.
  pub fn connect(&self, observer: impl Fn(&SelectionStore, SelectionEvent) + 'static) -> ObserverId {
    let id = ObserverId(self.next_observer.get());
    self.next_observer.set(id.0 + 1);
    self.observers.borrow_mut().push((id, Rc::new(observer)));
    id
  }

  pub fn disconnect(&self, id: ObserverId) {
    self.observers.borrow_mut().retain(|(observer, _)| *observer != id);
  }

  fn notify(&self, event: SelectionEvent) {
    let observers: Vec<Observer> = self.observers.borrow().iter().map(|(_, o)| Rc::clone(o)).collect();
    for observer in observers {
      observer(self, event);
    }
  }

  fn edit(&self, change: impl FnOnce(&mut Selection) -> bool) -> bool {
    let changed = change(&mut self.selection.borrow_mut());
    if changed {
      self.notify(SelectionEvent::Selection);
    }
    changed
  }

  /// Applies a click (see `Selection::click`); returns whether the selection changed.
  pub fn click(&self, mode: ClickMode, item: Option<SelectionItem>) -> bool {
    self.edit(|selection| selection.click(mode, item))
  }

  pub fn clear(&self) -> bool {
    self.edit(Selection::clear)
  }

  /// Makes `items` the selection.
  pub fn set(&self, items: impl IntoIterator<Item = SelectionItem>) -> bool {
    self.edit(|selection| selection.set(items))
  }

  /// Drops the items of bodies that are not kept (they vanished from the scene or were hidden). Observers are told it is
  /// the program that changed the selection, not a click (see `is_retargeting`).
  pub fn retain_bodies(&self, keep: impl Fn(BodyId) -> bool) -> bool {
    self.retargeting.set(true);
    let changed = self.edit(|selection| selection.retain_bodies(keep));
    self.retargeting.set(false);
    changed
  }

  pub fn retain_sketches(&self, keep: impl Fn(u64) -> bool) -> bool {
    self.edit(|selection| selection.retain_sketches(keep))
  }

  pub fn retarget(&self, body: BodyId, old: &BodyGeometry, new: &BodyGeometry) -> bool {
    self.retargeting.set(true);
    let changed = self.edit(|selection| selection.retarget(body, old, new));
    self.retargeting.set(false);
    changed
  }

  /// Whether the observers are being told about a retarget: the body was tessellated again (a preview came or went), the
  /// items were not changed by the user.
  pub fn is_retargeting(&self) -> bool {
    self.retargeting.get()
  }

  /// Sets the hovered item; observers hear about a change only.
  pub fn set_hover(&self, item: Option<SelectionItem>) -> bool {
    if self.hover.get() == item {
      return false;
    }
    self.hover.set(item);
    self.notify(SelectionEvent::Hover);
    true
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::viewport::geometry::BodyKind;

  const A: BodyId = BodyId(1);
  const B: BodyId = BodyId(2);

  fn face(body: BodyId, index: u32) -> SelectionItem {
    SelectionItem::Face { body, index }
  }

  #[test]
  fn a_plain_click_replaces_and_a_click_on_nothing_clears() {
    let mut selection = Selection::default();
    assert!(selection.click(ClickMode::Replace, Some(face(A, 1))));
    assert!(selection.click(ClickMode::Replace, Some(face(A, 2))));
    assert_eq!(selection.items(), [face(A, 2)]);
    assert!(
      !selection.click(ClickMode::Replace, Some(face(A, 2))),
      "same item: no change"
    );
    assert!(selection.click(ClickMode::Replace, None));
    assert!(selection.is_empty());
    assert!(!selection.click(ClickMode::Replace, None));
  }

  #[test]
  fn ctrl_toggles_in_order_and_empty_space_keeps_the_selection() {
    let mut selection = Selection::default();
    for item in [face(A, 1), face(A, 2), SelectionItem::Body(B)] {
      selection.click(ClickMode::Toggle, Some(item));
    }
    assert_eq!(selection.len(), 3);
    assert!(selection.click(ClickMode::Toggle, Some(face(A, 1))), "toggling off");
    assert_eq!(selection.items(), [face(A, 2), SelectionItem::Body(B)]);
    assert!(!selection.click(ClickMode::Toggle, None));
    assert!(!selection.click(ClickMode::Add, None));
    assert_eq!(selection.len(), 2);
  }

  #[test]
  fn add_never_duplicates_and_modifiers_choose_the_mode() {
    let mut selection = Selection::default();
    assert!(selection.add(face(A, 1)));
    assert!(!selection.add(face(A, 1)));
    assert_eq!(ClickMode::from_modifiers(true, false), ClickMode::Toggle);
    assert_eq!(ClickMode::from_modifiers(true, true), ClickMode::Toggle);
    assert_eq!(ClickMode::from_modifiers(false, true), ClickMode::Add);
    assert_eq!(ClickMode::from_modifiers(false, false), ClickMode::Replace);
  }

  #[test]
  fn set_drops_duplicates_and_reports_changes() {
    let mut selection = Selection::default();
    assert!(selection.set([face(A, 1), face(A, 1), face(A, 2)]));
    assert_eq!(selection.len(), 2);
    assert!(!selection.set([face(A, 1), face(A, 2)]));
  }

  #[test]
  fn items_know_their_kind_and_body() {
    assert_eq!(SelectionItem::Body(A).kind(), ItemKind::Body);
    assert_eq!(face(B, 0).body(), Some(B));
    let sketch = SelectionItem::SketchElement { sketch: 3, element: 4 };
    assert_eq!((sketch.kind(), sketch.body()), (ItemKind::SketchElement, None));
  }

  #[test]
  fn bodies_that_vanish_take_their_items_along() {
    let mut selection = Selection::default();
    selection.set([
      face(A, 1),
      SelectionItem::Body(B),
      SelectionItem::SketchElement { sketch: 1, element: 1 },
    ]);
    assert!(selection.retain_bodies(|id| id == B));
    assert_eq!(selection.len(), 2, "the sketch element has no body and stays");
    assert!(!selection.retain_bodies(|_| true));
  }

  #[test]
  fn sketches_that_vanish_take_their_items_along() {
    let mut selection = Selection::default();
    selection.set([
      SelectionItem::Sketch { sketch: 1 },
      SelectionItem::SketchElement { sketch: 2, element: 1 },
      SelectionItem::Profile { sketch: 3, profile: 9 },
      face(A, 1),
    ]);
    assert!(selection.retain_sketches(|sketch| sketch == 2));
    assert_eq!(selection.len(), 2, "the element of the kept sketch and the face stay");
    assert!(!selection.retain_sketches(|_| true));
  }

  fn geometry(faces: &[([f32; 3], f32)], points: &[[f32; 3]]) -> BodyGeometry {
    BodyGeometry {
      face_marks: faces
        .iter()
        .map(|&(center, size)| Mark {
          center,
          size,
          ..Mark::default()
        })
        .collect(),
      edge_marks: faces
        .iter()
        .map(|&(center, size)| Mark {
          center,
          size,
          ..Mark::default()
        })
        .collect(),
      points: points.to_vec(),
      bounds: crate::viewport::bounds::Aabb::from_points([[0.0; 3], [100.0; 3]]),
      ..BodyGeometry::blank(1, BodyKind::Solid)
    }
  }

  #[test]
  fn a_selection_follows_faces_that_got_a_new_index_and_drops_those_that_are_gone() {
    let old = geometry(
      &[([0.0; 3], 10.0), ([10.0; 3], 20.0), ([20.0; 3], 30.0)],
      &[[1.0; 3], [2.0; 3]],
    );
    let new = geometry(
      &[([10.0; 3], 20.0), ([0.0; 3], 10.0), ([20.0, 20.0, 21.0], 30.0)],
      &[[2.0; 3], [1.0; 3]],
    );
    let mut selection = Selection::default();
    selection.set([
      face(A, 0),
      face(A, 1),
      face(A, 2),
      SelectionItem::Edge { body: A, index: 1 },
      SelectionItem::Vertex { body: A, index: 0 },
      face(B, 0),
    ]);
    assert!(selection.retarget(A, &old, &new));
    assert_eq!(
      selection.items(),
      [
        face(A, 1),
        face(A, 0),
        SelectionItem::Edge { body: A, index: 0 },
        SelectionItem::Vertex { body: A, index: 1 },
        face(B, 0),
      ],
      "face 2 moved by 1 mm and is gone; the other body is untouched"
    );
    assert!(!selection.retarget(A, &new, &new), "same geometry: nothing changes");
  }

  fn flat(center: [f32; 3], size: f32, normal: [f32; 3]) -> Mark {
    Mark {
      center,
      size,
      kind: Some(daidalos_model::document::GeometryKind::Plane),
      normal: Some(normal),
    }
  }

  #[test]
  fn the_other_side_of_a_thin_wall_is_not_the_same_face() {
    let with = |marks: Vec<Mark>| BodyGeometry {
      face_marks: marks,
      bounds: crate::viewport::bounds::Aabb::from_points([[0.0; 3], [100.0; 3]]),
      ..BodyGeometry::blank(1, BodyKind::Solid)
    };
    // The outer wall looks to +x at x = 10; after the wall got thinner only the inner wall (looking to -x) is within the
    // tolerance of that place.
    let old = with(vec![flat([10.0, 5.0, 5.0], 50.0, [1.0, 0.0, 0.0])]);
    let new = with(vec![flat([10.005, 5.0, 5.0], 50.0, [-1.0, 0.0, 0.0])]);
    let mut selection = Selection::default();
    selection.set([face(A, 0)]);
    assert!(selection.retarget(A, &old, &new));
    assert!(selection.is_empty());
    let same_way = with(vec![flat([10.005, 5.0, 5.0], 50.0, [1.0, 0.0, 0.0])]);
    selection.set([face(A, 0)]);
    assert!(!selection.retarget(A, &old, &same_way), "same side: kept");
  }

  #[test]
  fn another_mesh_preset_of_the_same_shape_keeps_the_indices() {
    let cylinder = |area: f32, shape: u64| BodyGeometry {
      face_marks: vec![
        Mark {
          center: [0.0; 3],
          size: area,
          ..Mark::default()
        };
        3
      ],
      edge_marks: vec![Mark::default(); 2],
      points: vec![[1.0; 3]],
      bounds: crate::viewport::bounds::Aabb::from_points([[0.0; 3], [10.0; 3]]),
      ..BodyGeometry::blank(1, BodyKind::Solid).with_shape(shape)
    };
    // A coarse mesh of a cylinder wall is 8 % smaller than a fine one: by marks alone that is another face.
    let (fine, coarse) = (cylinder(100.0, 7), cylinder(92.0, 7));
    let mut selection = Selection::default();
    let items = [
      face(A, 2),
      SelectionItem::Edge { body: A, index: 1 },
      SelectionItem::Vertex { body: A, index: 0 },
    ];
    selection.set(items);
    assert!(!selection.retarget(A, &fine, &coarse));
    assert_eq!(selection.items(), items);
    let other_shape = cylinder(92.0, 8);
    assert!(
      selection.retarget(A, &fine, &other_shape),
      "another shape: matched by marks, the 8 % area is too much"
    );
  }

  #[test]
  fn a_face_of_another_size_is_not_the_same_face() {
    let old = geometry(&[([0.0; 3], 10.0)], &[]);
    let new = geometry(&[([0.0; 3], 14.0)], &[]);
    let mut selection = Selection::default();
    selection.set([face(A, 0)]);
    assert!(selection.retarget(A, &old, &new));
    assert!(selection.is_empty());
  }

  #[test]
  fn the_store_tells_observers_about_changes_only_and_survives_reentrancy() {
    let store = SelectionStore::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let id = store.connect({
      let log = Rc::clone(&log);
      move |store, event| log.borrow_mut().push((event, store.len(), store.hover()))
    });
    store.click(ClickMode::Replace, Some(face(A, 1)));
    store.click(ClickMode::Replace, Some(face(A, 1)));
    store.set_hover(Some(face(A, 2)));
    store.set_hover(Some(face(A, 2)));
    store.clear();
    assert_eq!(
      *log.borrow(),
      [
        (SelectionEvent::Selection, 1, None),
        (SelectionEvent::Hover, 1, Some(face(A, 2))),
        (SelectionEvent::Selection, 0, Some(face(A, 2))),
      ]
    );
    store.disconnect(id);
    store.click(ClickMode::Toggle, Some(face(A, 3)));
    assert_eq!(log.borrow().len(), 3);
    let again = SelectionStore::new();
    again.connect(|store, event| {
      if event == SelectionEvent::Selection && store.len() == 1 {
        store.set_hover(Some(SelectionItem::Body(A)));
      }
    });
    again.click(ClickMode::Replace, Some(face(A, 1)));
    assert_eq!(again.hover(), Some(SelectionItem::Body(A)));
  }

  #[test]
  fn filters_round_trip_and_smart_is_the_default() {
    for filter in PickFilter::ALL {
      assert_eq!(PickFilter::parse(filter.as_str()), Some(filter));
      assert!(!filter.label().is_empty());
    }
    assert_eq!(PickFilter::parse("x"), None);
    assert_eq!(PickFilter::default(), PickFilter::Smart);
  }
}
