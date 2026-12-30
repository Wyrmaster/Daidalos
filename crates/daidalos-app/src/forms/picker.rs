//! What a click in the viewport does to an open form (FR-16, FR-17): the viewport selection is given to the fields that
//! fit it (`route.rs`), with the field's "Select" toggle off (the first field that fits and waits) or on (that field
//! only). A selection made before the form opened is taken over, a click on empty space changes nothing, and the field
//! that waits makes the viewport pick what it wants.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use adw::prelude::*;

use super::capture::{Expander, expand_item, filter_for, filter_with, from_selection, origin_value, origin_wanted};
use super::field::{RefKind, RefValue};
use super::pickset::PickSet;
use super::route::{Router, plural};
use super::session::FormSession;
use crate::viewport::origin::{OriginPick, OriginWanted};
use crate::viewport::origin_pick::OriginHandler;
use crate::viewport::selection::{ObserverId, PickFilter, SelectionEvent, SelectionItem, SelectionStore};
use crate::viewport::widget::{ItemReference, Viewport};

/// What a reference field holds: its kind, whether it takes several and whether their order counts (a list).
#[derive(Clone, Copy)]
pub struct RefSpec {
  pub kind: RefKind,
  pub multiple: bool,
  pub ordered: bool,
}

impl RefSpec {
  /// Faces and edges are collected over several clicks: a click toggles the item (see `PickSet`).
  pub fn accumulates(self) -> bool {
    self.multiple && !self.ordered && matches!(self.kind, RefKind::Face | RefKind::Edge)
  }
}

/// What the field says when a pick comes from a step after the edited one.
pub const NOT_BEFORE_THE_STEP: &str = "That comes after this feature in the timeline and cannot be used by it.";

/// How many scene updates a click that came while the preview showed waits for the real model.
const RETRIES: u8 = 4;

/// What `sync_filter` does to the viewport's filter stack.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FilterPlan {
  /// The filter this picker pushed before is popped.
  pub pop: bool,
  /// The filter to push.
  pub push: Option<PickFilter>,
}

/// Which filter changes a picker makes when the form asks for `wanted` (pure). A picker that was stopped (`live` is false:
/// its form was closed, and a preview that finishes late still tells the panel) changes nothing, so it can never push a
/// filter that nobody pops again.
pub fn plan_filter(live: bool, pushed: Option<PickFilter>, wanted: Option<PickFilter>) -> FilterPlan {
  if !live || wanted == pushed {
    return FilterPlan::default();
  }
  FilterPlan {
    pop: pushed.is_some(),
    push: wanted,
  }
}

/// What the viewport is told about the origin axes and planes (FR-27): only a live picker asks for them, a stopped one
/// asks for nothing (which is also how `stop` switches them off again).
pub fn origin_ask(live: bool, asked: Option<RefKind>) -> OriginWanted {
  asked.filter(|_| live).map_or_else(Default::default, origin_wanted)
}

/// A reference field the picker fills.
struct PickField {
  id: &'static str,
  spec: RefSpec,
  /// What the field took from the selection, for the items that go again.
  tracker: Rc<RefCell<PickSet>>,
  toggle: Option<gtk::glib::WeakRef<gtk::ToggleButton>>,
}

pub struct Picker {
  form: Rc<FormSession>,
  viewport: Rc<Viewport>,
  router: RefCell<Router>,
  fields: RefCell<Vec<PickField>>,
  /// The field whose "Select" toggle is on.
  selecting: Cell<Option<&'static str>>,
  /// The pick filter of the field that waits (`None`: none pushed).
  waiting_filter: Cell<Option<PickFilter>>,
  /// The filter the toggle of the field pushed.
  pushed: Cell<bool>,
  observer: Cell<Option<ObserverId>>,
  /// How often a click that resolved against a preview is still made again when the real model is on screen.
  retry: Cell<u8>,
  /// Whether the picker listens (the scene observer of the viewport cannot be taken away).
  live: Cell<bool>,
  /// The handler this picker gave the viewport for clicks on origin axes and planes.
  origin_handler: RefCell<Option<OriginHandler>>,
}

/// The viewport's expansions of a pick, and the closed profiles of a sketch of the form's document.
struct PickExpander<'a> {
  viewport: &'a Viewport,
  form: &'a FormSession,
}

impl Expander for PickExpander<'_> {
  fn edges_of_face(&self, face: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    self.viewport.edges_of_face(face)
  }

  fn tangent_chain(&self, edge: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    self.viewport.tangent_chain_of(edge)
  }

  fn profiles_of(&self, sketch: u64) -> Result<Vec<SelectionItem>, String> {
    self.form.sketch_profiles(sketch)
  }
}

impl Picker {
  pub fn new(form: &Rc<FormSession>, viewport: &Rc<Viewport>) -> Rc<Self> {
    Rc::new(Self {
      form: Rc::clone(form),
      viewport: Rc::clone(viewport),
      router: RefCell::default(),
      fields: RefCell::default(),
      selecting: Cell::new(None),
      waiting_filter: Cell::new(None),
      pushed: Cell::new(false),
      observer: Cell::new(None),
      retry: Cell::new(0),
      live: Cell::new(false),
      origin_handler: RefCell::default(),
    })
  }

  /// Makes a reference field known to the picker; its tracker is returned for the chips.
  pub fn register(&self, id: &'static str, spec: RefSpec, toggle: Option<&gtk::ToggleButton>) -> Rc<RefCell<PickSet>> {
    let tracker: Rc<RefCell<PickSet>> = Rc::default();
    self.fields.borrow_mut().push(PickField {
      id,
      spec,
      tracker: Rc::clone(&tracker),
      toggle: toggle.map(ObjectExt::downgrade),
    });
    tracker
  }

  /// Starts listening to the selection, takes over what is selected, and makes the viewport pick what the form waits for.
  pub fn start(self: &Rc<Self>) {
    let weak: Weak<Self> = Rc::downgrade(self);
    let id = self.viewport.selection().connect(move |_, event| {
      if let Some(picker) = weak.upgrade().filter(|_| event == SelectionEvent::Selection) {
        picker.selection_changed();
      }
    });
    self.observer.set(Some(id));
    self.live.set(true);
    let again: Weak<Self> = Rc::downgrade(self);
    self.viewport.connect_scene_changed(move || {
      if let Some(picker) = again.upgrade() {
        picker.scene_changed();
      }
    });
    self.viewport.set_additive_clicks(self.form.wants_additive());
    let origin: Weak<Self> = Rc::downgrade(self);
    let handler: OriginHandler = Rc::new(move |pick| {
      if let Some(picker) = origin.upgrade().filter(|picker| picker.live.get()) {
        picker.origin_picked(pick);
      }
    });
    self.viewport.set_origin_handler(Rc::clone(&handler));
    *self.origin_handler.borrow_mut() = Some(handler);
    self.selection_changed();
    self.sync_filter();
  }

  /// Gives everything back: the observer, the filters and the click mode.
  pub fn stop(&self) {
    self.live.set(false);
    if let Some(id) = self.observer.take() {
      self.viewport.selection().disconnect(id);
    }
    self.set_selecting(None);
    self.release_filters();
    self.viewport.set_additive_clicks(false);
    if let Some(handler) = self.origin_handler.take() {
      self.viewport.clear_origin_handler(&handler);
    }
    self.form.set_picking(false);
  }

  /// The real model came on screen: a click that was made on the preview is made again.
  fn scene_changed(&self) {
    let pending = self.retry.get();
    if self.live.get() && !self.viewport.is_previewing() && pending > 0 {
      self.retry.set(pending - 1);
      self.viewport.repeat_click();
    }
  }

  /// The field whose "Select" toggle is on changed: the form and the viewport follow what is asked for.
  fn set_selecting(&self, id: Option<&'static str>) {
    self.selecting.set(id);
    let field = id.and_then(|id| self.field(id).map(|(spec, _)| (id, spec.kind)));
    self.form.set_selecting(field);
    self.publish_ask();
  }

  /// Tells the viewport whether a field asks for an axis: the origin axes are pickable only then (FR-27). The quads are
  /// shown by the tool while a field asks for a plane (`FeatureTool::origin_planes`).
  fn publish_ask(&self) {
    let wanted = origin_ask(self.live.get(), self.form.asked().map(|(_, kind)| kind));
    self.viewport.set_origin_axes(wanted.axes);
  }

  /// A click on an origin axis or plane in the viewport fills the field that asks for it, like its list choice.
  fn origin_picked(&self, pick: OriginPick) {
    let Some((id, kind)) = self.form.asked() else {
      return;
    };
    let (Some(value), Some((spec, _))) = (origin_value(kind, pick), self.field(id)) else {
      return;
    };
    self.fill_one(id, spec, vec![value]);
  }

  fn release_filters(&self) {
    if self.pushed.replace(false) {
      self.viewport.pop_pick_filter();
    }
    if self.waiting_filter.take().is_some() {
      self.viewport.pop_pick_filter();
    }
  }

  // ----- the select toggles -----

  /// The "Select" toggle of a field went on or off.
  pub fn armed(&self, id: &'static str, on: bool) {
    let Some((spec, _)) = self.field(id) else {
      return;
    };
    if on {
      self.arm(id, spec);
      // A selection made earlier fills a field that is still empty.
      if self.form.values().refs(id).is_empty() {
        self.router.borrow_mut().unsee_unowned();
      }
      self.selection_changed();
    } else if self.selecting.get() == Some(id) {
      self.disarm(spec);
    }
  }

  fn arm(&self, id: &'static str, spec: RefSpec) {
    if let Some(other) = self.selecting.get().filter(|other| *other != id) {
      self.switch_off(other);
    }
    if self.waiting_filter.take().is_some() {
      self.viewport.pop_pick_filter();
    }
    let rules = self.form.pick_rules(id);
    self
      .viewport
      .push_pick_filter(filter_with(spec.kind, rules).unwrap_or_default());
    self.pushed.set(true);
    if spec.accumulates() {
      self.viewport.set_additive_clicks(true);
    }
    // Faces and edges are referenced in the real model: the preview is hidden while this is on.
    self.set_selecting(Some(id));
    self.form.set_picking(spec.kind.needs_base_model());
  }

  fn disarm(&self, _spec: RefSpec) {
    self.set_selecting(None);
    self.form.set_picking(false);
    self.viewport.set_additive_clicks(self.form.wants_additive());
    if self.pushed.replace(false) {
      self.viewport.pop_pick_filter();
    }
    self.sync_filter();
  }

  /// Another field's toggle goes off because this one went on.
  fn switch_off(&self, id: &'static str) {
    let toggle = self
      .fields
      .borrow()
      .iter()
      .find(|field| field.id == id)
      .and_then(|field| field.toggle.as_ref().and_then(|toggle| toggle.upgrade()));
    self.set_selecting(None);
    if self.pushed.replace(false) {
      self.viewport.pop_pick_filter();
    }
    if let Some(toggle) = toggle {
      toggle.set_active(false);
    }
  }

  fn field(&self, id: &str) -> Option<(RefSpec, Rc<RefCell<PickSet>>)> {
    let fields = self.fields.borrow();
    let found = fields.iter().find(|field| field.id == id)?;
    Some((found.spec, Rc::clone(&found.tracker)))
  }

  /// The pick filter and the hint follow what the form waits for (while no toggle is on).
  pub fn sync_filter(&self) {
    // A form that was closed still tells its panel about changes (a preview that finishes late): nothing is pushed then.
    if !self.live.get() {
      return;
    }
    self.publish_ask();
    if self.selecting.get().is_some() {
      return;
    }
    let waiting = self.form.waiting();
    // A face or edge is referenced in the real model: while one is waited for the preview (which has nothing to show
    // yet) gives way to it, so that a click resolves.
    self
      .form
      .set_picking(waiting.is_some_and(|(_, kind)| kind.needs_base_model()));
    let wanted = waiting
      .or_else(|| self.form.collecting())
      .and_then(|(id, kind)| filter_with(kind, self.form.pick_rules(id)));
    let plan = plan_filter(self.live.get(), self.waiting_filter.get(), wanted);
    if plan.pop {
      self.waiting_filter.set(None);
      self.viewport.pop_pick_filter();
    }
    if let Some(filter) = plan.push {
      self.viewport.push_pick_filter(filter);
      self.waiting_filter.set(Some(filter));
    }
  }

  // ----- the selection -----

  /// The viewport selection changed: new items go to their fields, deselected ones leave them.
  fn selection_changed(&self) {
    let items = self.viewport.selection().items();
    if self.viewport.selection().is_retargeting() {
      // The items moved or vanished with the tessellation, not by a click: the fields keep what they hold.
      self.router.borrow_mut().freeze(&items);
      self
        .fields
        .borrow()
        .iter()
        .for_each(|field| field.tracker.borrow_mut().forget());
      return;
    }
    let targets = self.form.pick_targets();
    let routed = self.router.borrow_mut().update(&items, &targets, self.selecting.get());
    for id in routed.changed {
      self.apply(id);
    }
    self.say_ignored(&routed.ignored);
  }

  fn say_ignored(&self, ignored: &[SelectionItem]) {
    if ignored.is_empty() {
      return;
    }
    self
      .form
      .set_note(None, &format!("Not used here: {}.", describe(ignored)));
  }

  /// Puts what the field owns into the field.
  fn apply(&self, id: &'static str) {
    let Some((spec, tracker)) = self.field(id) else {
      return;
    };
    let owned = self.router.borrow().owned(id);
    if spec.multiple {
      self.apply_many(id, &owned, &tracker);
    } else if let Some(item) = owned.last() {
      self.apply_one(id, spec, item);
    }
  }

  fn apply_many(&self, id: &'static str, owned: &[SelectionItem], tracker: &Rc<RefCell<PickSet>>) {
    let spec_kind = self.field(id).map_or(RefKind::Body, |(spec, _)| spec.kind);
    let current = self.form.values().refs(id).to_vec();
    let failed: RefCell<Vec<SelectionItem>> = RefCell::default();
    let make = |item: &SelectionItem| {
      let made = self.refs_of(id, spec_kind, std::slice::from_ref(item));
      if made.is_err() {
        failed.borrow_mut().push(*item);
      }
      made
    };
    let update = tracker.borrow_mut().update(owned, &current, &make);
    let usable: Vec<RefValue> = update
      .refs
      .iter()
      .filter(|value| self.form.is_available(value))
      .cloned()
      .collect();
    let message = match (&update.problem, usable.len() != update.refs.len()) {
      (Some(problem), _) => problem.as_str(),
      (None, true) => NOT_BEFORE_THE_STEP,
      (None, false) => "",
    };
    // The refs first: the chips of the field decide which items are given up (`deselect_orphans`).
    self.form.set_refs(id, usable);
    match &update.problem {
      Some(problem) => self.problem(id, problem, &failed.borrow()),
      None => self.form.set_note(Some(id), message),
    }
  }

  fn apply_one(&self, id: &'static str, spec: RefSpec, item: &SelectionItem) {
    match self.refs_of(id, spec.kind, std::slice::from_ref(item)) {
      Ok(picked) => self.fill_one(id, spec, picked),
      Err(message) => self.problem(id, &message, std::slice::from_ref(item)),
    }
  }

  fn fill_one(&self, id: &'static str, spec: RefSpec, picked: Vec<RefValue>) {
    let usable: Vec<RefValue> = picked
      .into_iter()
      .filter(|value| self.form.is_available(value))
      .collect();
    let Some(first) = usable.into_iter().next() else {
      self.form.set_note(Some(id), NOT_BEFORE_THE_STEP);
      return;
    };
    self.form.set_refs(id, vec![first]);
    self.form.set_note(Some(id), "");
    if spec.kind.needs_base_model() && self.selecting.get() == Some(id) {
      self.turn_off_later(id);
    }
  }

  /// A face or edge is picked once: select mode ends, so that the preview comes back.
  fn turn_off_later(&self, id: &'static str) {
    let toggle = self
      .fields
      .borrow()
      .iter()
      .find(|field| field.id == id)
      .and_then(|field| field.toggle.clone());
    gtk::glib::idle_add_local_once(move || {
      if let Some(toggle) = toggle.and_then(|toggle| toggle.upgrade()) {
        toggle.set_active(false);
      }
    });
  }

  /// A pick that could not be used: the field says why. While a preview is shown the viewport's items belong to the
  /// preview, not to the model a reference points into: the items that failed leave the selection, the field's select
  /// mode is switched on (the preview is hidden then) and the click is made again when the real model is on screen.
  fn problem(&self, id: &'static str, message: &str, failed: &[SelectionItem]) {
    let toggle = self
      .fields
      .borrow()
      .iter()
      .find(|field| field.id == id)
      .and_then(|field| field.toggle.as_ref().and_then(|toggle| toggle.upgrade()));
    let again = self.retry.get() > 0;
    if again || (toggle.is_some() && self.viewport.is_previewing()) {
      // The click is made again once the model on screen is the one the references point into.
      self
        .form
        .set_note(Some(id), "Picking again: the preview is hidden while you pick.");
      let store = self.viewport.selection();
      store.set(store.items().into_iter().filter(|item| !failed.contains(item)));
      self.retry.set(if again { self.retry.get() } else { RETRIES });
      if let Some(toggle) = toggle {
        toggle.set_active(true);
      }
    } else {
      self.form.set_note(Some(id), message);
    }
  }

  /// The references of the items for a field: what a pick stands for (the edges of a face, the profiles of a sketch),
  /// then the references of those.
  fn refs_of(&self, id: &'static str, kind: RefKind, items: &[SelectionItem]) -> Result<Vec<RefValue>, String> {
    let rules = self.form.pick_rules(id);
    let expander = PickExpander {
      viewport: &self.viewport,
      form: &self.form,
    };
    let mut expanded = Vec::new();
    for item in items {
      expanded.extend(expand_item(kind, rules, item, &expander)?);
    }
    from_selection(kind, &expanded, &|item| match item {
      SelectionItem::SketchElement { sketch, element } => {
        self.form.path_through(*sketch, *element).map(ItemReference::Path)
      }
      other => self.viewport.reference_for(other),
    })
  }

  /// A chip that was removed also leaves the viewport selection (so a click on its item selects it again).
  pub fn deselect_orphans(&self, id: &str, current: &[RefValue]) {
    let Some((_, tracker)) = self.field(id) else {
      return;
    };
    let gone = tracker.borrow_mut().orphans(current);
    if gone.is_empty() {
      return;
    }
    let store: Rc<SelectionStore> = self.viewport.selection();
    let remaining: Vec<SelectionItem> = store.items().into_iter().filter(|item| !gone.contains(item)).collect();
    store.set(remaining);
  }
}

/// `1 body, 2 faces` for the note about items no field takes.
fn describe(items: &[SelectionItem]) -> String {
  use crate::viewport::selection::ItemKind;
  let kinds = [
    (ItemKind::Body, RefKind::Body),
    (ItemKind::Face, RefKind::Face),
    (ItemKind::Edge, RefKind::Edge),
  ];
  let mut parts: Vec<String> = kinds
    .iter()
    .filter_map(|(item_kind, kind)| {
      let count = items.iter().filter(|item| item.kind() == *item_kind).count();
      (count > 0).then(|| {
        format!(
          "{count} {}",
          if count == 1 {
            kind.noun().to_string()
          } else {
            plural(*kind)
          }
        )
      })
    })
    .collect();
  let other = items
    .iter()
    .filter(|item| !matches!(item.kind(), ItemKind::Body | ItemKind::Face | ItemKind::Edge))
    .count();
  if other > 0 {
    parts.push(format!("{other} other"));
  }
  parts.join(", ")
}

/// The hint over the viewport while the form waits for a pick (`Pick edges`).
pub fn waiting_hint(form: &FormSession) -> Option<String> {
  let (_, kind) = form.waiting()?;
  filter_for(kind)?;
  match kind {
    RefKind::Axis => Some("Pick an axis in the viewport.".to_string()),
    RefKind::Plane => Some("Pick a plane in the viewport.".to_string()),
    _ => Some(format!("Pick {} in the viewport.", plural(kind))),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The viewport's filter stack as `sync_filter` and `stop` drive it.
  #[derive(Default)]
  struct Stack {
    filters: Vec<PickFilter>,
    pushed: Option<PickFilter>,
  }

  impl Stack {
    fn sync(&mut self, live: bool, wanted: Option<PickFilter>) {
      let plan = plan_filter(live, self.pushed, wanted);
      if plan.pop {
        self.pushed = None;
        self.filters.pop();
      }
      if let Some(filter) = plan.push {
        self.filters.push(filter);
        self.pushed = Some(filter);
      }
    }

    /// `stop`: what the picker pushed is popped.
    fn stop(&mut self) {
      if self.pushed.take().is_some() {
        self.filters.pop();
      }
    }
  }

  #[test]
  fn a_stopped_picker_pushes_no_filter_for_faces_edges_or_vertices() {
    // Hole asks for a face, Pattern for edges, an axis field for vertices or edges: the filters the leak showed.
    for kind in [
      RefKind::Face,
      RefKind::Edge,
      RefKind::Point,
      RefKind::Axis,
      RefKind::Plane,
    ] {
      let wanted = filter_with(kind, Default::default());
      let mut stack = Stack::default();
      stack.sync(true, wanted);
      assert_eq!(stack.filters.len(), 1, "{kind:?} is pushed while the picker is live");
      stack.stop();
      assert!(stack.filters.is_empty());
      stack.sync(false, wanted);
      stack.sync(false, None);
      assert!(
        stack.filters.is_empty(),
        "{kind:?}: a late form update after stop pushed a filter"
      );
    }
  }

  #[test]
  fn a_live_picker_replaces_its_filter_and_keeps_it_when_nothing_changes() {
    let mut stack = Stack::default();
    stack.sync(true, Some(PickFilter::Faces));
    stack.sync(true, Some(PickFilter::Faces));
    assert_eq!(stack.filters, [PickFilter::Faces]);
    stack.sync(true, Some(PickFilter::Edges));
    assert_eq!(stack.filters, [PickFilter::Edges]);
    stack.sync(true, None);
    assert!(stack.filters.is_empty());
  }

  #[test]
  fn only_a_live_picker_asks_for_the_origin_axes_and_planes() {
    assert!(origin_ask(true, Some(RefKind::Axis)).axes);
    assert!(origin_ask(true, Some(RefKind::Plane)).planes);
    assert_eq!(origin_ask(false, Some(RefKind::Axis)), OriginWanted::default());
    assert_eq!(origin_ask(false, Some(RefKind::Plane)), OriginWanted::default());
    assert_eq!(origin_ask(true, None), OriginWanted::default());
  }
}
