//! The GTK rendering of a `FormSession` in the properties panel: an `AdwPreferencesGroup` with one row per field
//! (expression entry with its evaluated value and inline error, switch, combo, reference picker with chips), the
//! status of the preview, and the Cancel and OK buttons. The widgets only call the session's setters and redraw from
//! `FormSession::view()`; nothing here knows a particular feature.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::capture::{Expander, expand_item, filter_for, filter_with, from_selection};
use super::field::{FieldDesc, FieldKind, RefKind, RefValue, moved};
use super::pickset::PickSet;
use super::preview::PreviewStatus;
use super::session::{FieldStatus, FieldView, FormSession, Request};
use crate::viewport::selection::{SelectionEvent, SelectionItem};
use crate::viewport::widget::Viewport;

/// One field's widgets: the list rows it adds and how it redraws from the session's view.
struct Row {
  id: &'static str,
  /// Everything the field adds to the group.
  rows: Vec<gtk::Widget>,
  /// The rows that are shown exactly when the field is visible (the others decide for themselves).
  follow: Vec<gtk::Widget>,
  update: Box<dyn Fn(&FieldView)>,
}

/// The form in the properties panel.
pub struct FormPanel {
  pub widget: gtk::Box,
  form: Rc<FormSession>,
  rows: Vec<Row>,
  status: gtk::Label,
  ok: gtk::Button,
  captures: Vec<(&'static str, gtk::ToggleButton)>,
}

fn error_label() -> (gtk::ListBoxRow, gtk::Label) {
  let label = gtk::Label::new(None);
  label.set_wrap(true);
  label.set_xalign(0.0);
  label.set_margin_top(6);
  label.set_margin_bottom(6);
  label.set_margin_start(12);
  label.set_margin_end(12);
  label.add_css_class("error");
  let row = gtk::ListBoxRow::new();
  row.set_child(Some(&label));
  row.set_activatable(false);
  row.set_selectable(false);
  row.set_visible(false);
  (row, label)
}

fn set_css(widget: &impl IsA<gtk::Widget>, class: &str, on: bool) {
  if on {
    widget.add_css_class(class);
  } else {
    widget.remove_css_class(class);
  }
}

// ----- expression -----

fn expression_row(form: &Rc<FormSession>, desc: &FieldDesc) -> Row {
  let entry = adw::EntryRow::builder().title(desc.label).build();
  entry.set_text(form.values().text(desc.id));
  entry.set_tooltip_text(Some(desc.hint));
  let value = gtk::Label::new(None);
  value.add_css_class("dim-label");
  value.add_css_class("numeric");
  entry.add_suffix(&value);
  let id = desc.id;
  let target = Rc::clone(form);
  entry.connect_changed(move |entry| target.set_text(id, &entry.text()));
  let target = Rc::clone(form);
  entry.connect_entry_activated(move |_| target.request(Request::Confirm));
  let (error_row, error_text) = error_label();
  let (update_entry, source) = (entry.clone(), Rc::clone(form));
  Row {
    id,
    rows: vec![entry.clone().upcast(), error_row.clone().upcast()],
    follow: vec![entry.upcast()],
    update: Box::new(move |view| {
      let text = source.values().text(id).to_string();
      if update_entry.text() != text {
        update_entry.set_text(&text);
      }
      let (shown, message) = match &view.status {
        FieldStatus::Value(text) => (text.as_str(), None),
        FieldStatus::Error { message, .. } => ("", Some(message.as_str())),
        _ => ("", None),
      };
      value.set_text(shown);
      error_text.set_text(message.unwrap_or(""));
      error_row.set_visible(message.is_some() && view.visible);
      set_css(&update_entry, "error", message.is_some());
      set_css(&update_entry, "warning", matches!(view.status, FieldStatus::Missing(_)));
    }),
  }
}

// ----- switch and choice -----

fn switch_row(form: &Rc<FormSession>, desc: &FieldDesc) -> Row {
  let row = adw::SwitchRow::builder().title(desc.label).subtitle(desc.hint).build();
  row.set_active(form.values().flag(desc.id));
  let (id, target) = (desc.id, Rc::clone(form));
  row.connect_active_notify(move |row| target.set_bool(id, row.is_active()));
  let (shown, hint, source) = (row.clone(), desc.hint, Rc::clone(form));
  Row {
    id,
    rows: vec![row.clone().upcast()],
    follow: vec![row.upcast()],
    update: Box::new(move |view| {
      shown.set_active(source.values().flag(id));
      shown.set_subtitle(&subtitle_of(view, hint));
    }),
  }
}

fn choice_row(form: &Rc<FormSession>, desc: &FieldDesc, names: &[&'static str]) -> Row {
  let row = adw::ComboRow::builder()
    .title(desc.label)
    .model(&gtk::StringList::new(names))
    .build();
  row.set_selected(form.values().choice(desc.id) as u32);
  if let Some(reason) = form.locked(desc.id) {
    row.set_sensitive(false);
    row.set_subtitle(reason);
  }
  let (id, target) = (desc.id, Rc::clone(form));
  row.connect_selected_notify(move |row| target.set_choice(id, row.selected() as usize));
  let (shown, locked, source) = (row.clone(), form.locked(desc.id).is_some(), Rc::clone(form));
  Row {
    id,
    rows: vec![row.clone().upcast()],
    follow: vec![row.upcast()],
    update: Box::new(move |view| {
      // The values can change without the widget (an edit made in code, a form reset): the row follows them.
      shown.set_selected(source.values().choice(id) as u32);
      if !locked {
        shown.set_subtitle(view.hint.as_deref().unwrap_or(""));
      }
    }),
  }
}

// ----- references -----

/// The tallest the list of candidates grows before it scrolls, in pixels.
const MAX_POPOVER_HEIGHT: i32 = 320;

/// What a reference field holds: its kind, whether it takes several and whether their order counts (a list).
#[derive(Clone, Copy)]
struct RefSpec {
  kind: RefKind,
  multiple: bool,
  ordered: bool,
}

impl RefSpec {
  /// Faces and edges are collected over several clicks: a click toggles the item (see `PickSet`).
  fn accumulates(self) -> bool {
    self.multiple && !self.ordered && matches!(self.kind, RefKind::Face | RefKind::Edge)
  }
}

/// The viewport's expansions of a pick.
struct ViewportExpander<'a>(&'a Viewport);

impl Expander for ViewportExpander<'_> {
  fn edges_of_face(&self, face: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    self.0.edges_of_face(face)
  }

  fn tangent_chain(&self, edge: &SelectionItem) -> Result<Vec<SelectionItem>, String> {
    self.0.tangent_chain_of(edge)
  }
}

/// The references after toggling `value` in the current ones.
fn toggled(current: &[RefValue], value: &RefValue, on: bool, multiple: bool) -> Vec<RefValue> {
  let mut refs: Vec<RefValue> = if multiple { current.to_vec() } else { Vec::new() };
  refs.retain(|known| known != value);
  if on {
    refs.push(value.clone());
  }
  refs
}

/// Applies a change to the field's references, not inside the click that asked for it: the update replaces the widgets
/// of the entries, the pressed button among them.
fn later(form: &Rc<FormSession>, id: &'static str, refs: Vec<RefValue>) {
  let target = Rc::clone(form);
  glib::idle_add_local_once(move || target.set_refs(id, refs));
}

/// The item on screen that a chip stands for, while the real model is shown.
fn item_of(viewport: &Viewport, value: &RefValue) -> Option<SelectionItem> {
  match value {
    RefValue::Edge(edge) => viewport.item_of_edge(edge),
    RefValue::Face(face) => viewport.item_of_face(face),
    _ => None,
  }
}

/// Hovering a chip lights its edge or face in the viewport (only while the real model is shown, which is when the field is
/// in select mode: the references' indices belong to that model).
fn light_on_hover(button: &gtk::Button, form: &Rc<FormSession>, viewport: &Rc<Viewport>, value: &RefValue) {
  if !matches!(value, RefValue::Edge(_) | RefValue::Face(_)) {
    return;
  }
  let motion = gtk::EventControllerMotion::new();
  let (enter_form, enter_viewport, enter_value) = (Rc::clone(form), Rc::clone(viewport), value.clone());
  motion.connect_enter(move |_, _, _| {
    if enter_form.is_picking() {
      enter_viewport
        .selection()
        .set_hover(item_of(&enter_viewport, &enter_value));
    }
  });
  let leave_viewport = Rc::clone(viewport);
  motion.connect_leave(move |_| {
    leave_viewport.selection().set_hover(None);
  });
  button.add_controller(motion);
}

fn chip(
  form: &Rc<FormSession>,
  viewport: &Rc<Viewport>,
  id: &'static str,
  refs: &[RefValue],
  index: usize,
) -> gtk::Button {
  let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
  content.append(&gtk::Label::new(Some(&form.chip_label(&refs[index]))));
  content.append(&gtk::Image::from_icon_name("window-close-symbolic"));
  let button = gtk::Button::new();
  button.set_child(Some(&content));
  button.add_css_class("pill");
  let name = form.chip_label(&refs[index]);
  button.set_tooltip_text(Some(&format!("Remove {name}")));
  button.update_property(&[gtk::accessible::Property::Label(&format!("Remove {name}"))]);
  light_on_hover(&button, form, viewport, &refs[index]);
  let (target, remaining) = (Rc::clone(form), refs.to_vec());
  button.connect_clicked(move |_| {
    let mut remaining = remaining.clone();
    remaining.remove(index);
    later(&target, id, remaining);
  });
  button
}

fn fill_chips(flow: &gtk::FlowBox, form: &Rc<FormSession>, viewport: &Rc<Viewport>, id: &'static str) {
  flow.remove_all();
  let refs = form.values().refs(id).to_vec();
  for index in 0..refs.len() {
    flow.append(&chip(form, viewport, id, &refs, index));
  }
}

/// A small flat icon button with a tooltip and an accessible name.
fn icon_button(icon: &str, label: &str, sensitive: bool) -> gtk::Button {
  let button = gtk::Button::from_icon_name(icon);
  button.add_css_class("flat");
  button.set_tooltip_text(Some(label));
  button.update_property(&[gtk::accessible::Property::Label(label)]);
  button.set_sensitive(sensitive);
  button
}

/// One entry of an ordered list: its number, its name, and the buttons that move it up or down or remove it.
fn list_entry(form: &Rc<FormSession>, id: &'static str, refs: &[RefValue], index: usize) -> gtk::Box {
  let entry = gtk::Box::new(gtk::Orientation::Horizontal, 6);
  let number = gtk::Label::new(Some(&format!("{}.", index + 1)));
  number.add_css_class("dim-label");
  number.add_css_class("numeric");
  let name = gtk::Label::new(Some(&form.chip_label(&refs[index])));
  name.set_xalign(0.0);
  name.set_hexpand(true);
  name.set_wrap(true);
  name.set_wrap_mode(gtk::pango::WrapMode::WordChar);
  name.set_tooltip_text(Some(&form.chip_label(&refs[index])));
  entry.append(&number);
  entry.append(&name);
  let controls = [
    ("go-up-symbolic", "Move up", index > 0, true),
    ("go-down-symbolic", "Move down", index + 1 < refs.len(), false),
  ];
  for (icon, label, enabled, up) in controls {
    let button = icon_button(icon, &format!("{label}: {}", form.chip_label(&refs[index])), enabled);
    let (target, current) = (Rc::clone(form), refs.to_vec());
    button.connect_clicked(move |_| later(&target, id, moved(&current, index, up)));
    entry.append(&button);
  }
  let remove = icon_button(
    "window-close-symbolic",
    &format!("Remove {}", form.chip_label(&refs[index])),
    true,
  );
  let (target, current) = (Rc::clone(form), refs.to_vec());
  remove.connect_clicked(move |_| {
    let mut remaining = current.clone();
    remaining.remove(index);
    later(&target, id, remaining);
  });
  entry.append(&remove);
  entry
}

fn fill_entries(list: &gtk::Box, form: &Rc<FormSession>, id: &'static str) {
  while let Some(child) = list.first_child() {
    list.remove(&child);
  }
  let refs = form.values().refs(id).to_vec();
  for index in 0..refs.len() {
    list.append(&list_entry(form, id, &refs, index));
  }
}

/// The popover that lists what a reference field can take. The list is made again when the candidates change (they can
/// depend on the other fields); the button is hidden while there is nothing to list.
fn candidate_menu(form: &Rc<FormSession>, id: &'static str, spec: RefSpec) -> (gtk::MenuButton, Rc<dyn Fn()>) {
  let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
  let syncing = Rc::new(Cell::new(false));
  let checks: Rc<RefCell<Vec<(gtk::CheckButton, RefValue)>>> = Rc::default();
  let button = gtk::MenuButton::new();
  button.set_icon_name("view-list-symbolic");
  let label = format!("Choose a {}", spec.kind.noun());
  button.set_tooltip_text(Some(&label));
  button.update_property(&[gtk::accessible::Property::Label(&label)]);
  button.add_css_class("flat");
  button.set_valign(gtk::Align::Center);
  let popover = gtk::Popover::new();
  // A long list scrolls instead of making the popover taller than the window.
  let scrolled = gtk::ScrolledWindow::new();
  scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
  scrolled.set_max_content_height(MAX_POPOVER_HEIGHT);
  scrolled.set_propagate_natural_height(true);
  scrolled.set_child(Some(&list));
  popover.set_child(Some(&scrolled));
  button.set_popover(Some(&popover));
  let (sync_form, shown_button) = (Rc::clone(form), button.clone());
  let sync = move || {
    let candidates = sync_form.candidates(id, spec.kind);
    let known: Vec<RefValue> = checks.borrow().iter().map(|(_, value)| value.clone()).collect();
    if known != candidates.iter().map(|(_, value)| value.clone()).collect::<Vec<_>>() {
      fill_checks(&sync_form, &list, &checks, &syncing, (id, spec), candidates);
    }
    shown_button.set_visible(!checks.borrow().is_empty());
    syncing.set(true);
    let current = sync_form.values().refs(id).to_vec();
    for (check, value) in checks.borrow().iter() {
      check.set_active(current.contains(value));
    }
    syncing.set(false);
  };
  sync();
  (button, Rc::new(sync))
}

type Checks = Rc<RefCell<Vec<(gtk::CheckButton, RefValue)>>>;

fn fill_checks(
  form: &Rc<FormSession>,
  list: &gtk::Box,
  checks: &Checks,
  syncing: &Rc<Cell<bool>>,
  (id, spec): (&'static str, RefSpec),
  candidates: Vec<(String, RefValue)>,
) {
  while let Some(child) = list.first_child() {
    list.remove(&child);
  }
  checks.borrow_mut().clear();
  for (label, value) in candidates {
    let check = gtk::CheckButton::with_label(&label);
    let (target, picked, guard) = (Rc::clone(form), value.clone(), Rc::clone(syncing));
    check.connect_toggled(move |check| {
      if !guard.get() {
        let refs = toggled(target.values().refs(id), &picked, check.is_active(), spec.multiple);
        target.set_refs(id, refs);
      }
    });
    list.append(&check);
    checks.borrow_mut().push((check, value));
  }
}

/// The "Select" toggle: while on, picking in the viewport sets the field.
fn capture_toggle(
  form: &Rc<FormSession>,
  viewport: &Rc<Viewport>,
  note: &adw::ActionRow,
  (id, spec): (&'static str, RefSpec),
  tracker: &Rc<RefCell<PickSet>>,
) -> Option<gtk::ToggleButton> {
  filter_for(spec.kind)?;
  let toggle = gtk::ToggleButton::with_label("Select");
  toggle.set_valign(gtk::Align::Center);
  let label = format!("Pick the {} in the viewport", spec.kind.noun());
  toggle.set_tooltip_text(Some(&label));
  toggle.update_property(&[gtk::accessible::Property::Label(&label)]);
  let handle = Rc::new(Cell::new(None));
  let pushed = Rc::new(Cell::new(false));
  let (form, viewport, note, tracker) = (Rc::clone(form), Rc::clone(viewport), note.clone(), Rc::clone(tracker));
  toggle.connect_toggled(move |toggle| {
    if toggle.is_active() {
      let filter = filter_with(spec.kind, form.pick_rules(id)).unwrap_or_default();
      viewport.push_pick_filter(filter);
      pushed.set(true);
      if spec.accumulates() {
        viewport.set_additive_clicks(true);
        tracker.borrow_mut().begin(&viewport.selection().items());
      }
      // Faces and edges are referenced in the real model: the preview is hidden while this is on.
      form.set_picking(spec.kind.needs_base_model());
      let observer = capture_observer(&form, &viewport, &note, (id, spec, toggle.downgrade()), &tracker);
      handle.set(Some(viewport.selection().connect(observer)));
    } else {
      form.set_picking(false);
      viewport.set_additive_clicks(false);
      if pushed.replace(false) {
        viewport.pop_pick_filter();
      }
      if let Some(observer) = handle.take() {
        viewport.selection().disconnect(observer);
      }
    }
  });
  Some(toggle)
}

fn capture_observer(
  form: &Rc<FormSession>,
  viewport: &Rc<Viewport>,
  note: &adw::ActionRow,
  (id, spec, toggle): (&'static str, RefSpec, glib::WeakRef<gtk::ToggleButton>),
  tracker: &Rc<RefCell<PickSet>>,
) -> impl Fn(&crate::viewport::selection::SelectionStore, SelectionEvent) + 'static {
  let (form, viewport, note) = (Rc::clone(form), Rc::downgrade(viewport), note.clone());
  let tracker = Rc::clone(tracker);
  move |store, event| {
    let Some(viewport) = viewport.upgrade().filter(|_| event == SelectionEvent::Selection) else {
      return;
    };
    let items = store.items();
    if spec.accumulates() {
      accumulate(&form, &viewport, (id, spec), &note, (&items, &tracker));
      return;
    }
    match from_selection(spec.kind, &items, &|item| viewport.reference_for(item)) {
      Ok(picked) if !picked.is_empty() => picked_refs(&form, (id, spec), picked, (&toggle, &note)),
      Ok(_) => {}
      Err(message) => note.set_subtitle(&message),
    }
  }
}

/// A selection change in a field that collects faces or edges: what was selected is added (with its expansion), what was
/// deselected goes.
fn accumulate(
  form: &Rc<FormSession>,
  viewport: &Rc<Viewport>,
  (id, spec): (&'static str, RefSpec),
  note: &adw::ActionRow,
  (items, tracker): (&[SelectionItem], &Rc<RefCell<PickSet>>),
) {
  let (rules, current) = (form.pick_rules(id), form.values().refs(id).to_vec());
  let expander = ViewportExpander(viewport);
  let make = |item: &SelectionItem| {
    let expanded = expand_item(spec.kind, rules, item, &expander)?;
    from_selection(spec.kind, &expanded, &|item| viewport.reference_for(item))
  };
  let update = tracker.borrow_mut().update(items, &current, &make);
  let usable: Vec<RefValue> = update
    .refs
    .iter()
    .filter(|value| form.is_available(value))
    .cloned()
    .collect();
  let message = match (&update.problem, usable.len() != update.refs.len()) {
    (Some(problem), _) => problem.as_str(),
    (None, true) => NOT_BEFORE_THE_STEP,
    (None, false) => "",
  };
  if !message.is_empty() {
    note.set_subtitle(message);
  }
  form.set_refs(id, usable);
}

/// What the field says when a pick comes from a step after the edited one.
const NOT_BEFORE_THE_STEP: &str = "That comes after this feature in the timeline and cannot be used by it.";

/// Puts a pick into the field. A face or edge is picked once: select mode ends, so that the preview comes back.
fn picked_refs(
  form: &Rc<FormSession>,
  (id, spec): (&'static str, RefSpec),
  picked: Vec<RefValue>,
  (toggle, note): (&glib::WeakRef<gtk::ToggleButton>, &adw::ActionRow),
) {
  let current = form.values().refs(id).to_vec();
  let usable: Vec<RefValue> = picked.into_iter().filter(|value| form.is_available(value)).collect();
  if usable.is_empty() {
    note.set_subtitle(NOT_BEFORE_THE_STEP);
    return;
  }
  form.set_refs(id, taken(spec, &current, usable));
  if !spec.multiple && spec.kind.needs_base_model() {
    let toggle = toggle.clone();
    glib::idle_add_local_once(move || {
      if let Some(toggle) = toggle.upgrade() {
        toggle.set_active(false);
      }
    });
  }
}

/// The references a pick gives the field: a single field takes the first, a list adds the new ones at its end and a
/// multiple field takes what is selected.
fn taken(spec: RefSpec, current: &[RefValue], picked: Vec<RefValue>) -> Vec<RefValue> {
  if spec.ordered {
    let mut refs = current.to_vec();
    refs.extend(picked.into_iter().filter(|value| !current.contains(value)));
    refs
  } else if spec.multiple {
    picked
  } else {
    picked.into_iter().take(1).collect()
  }
}

fn reference_row(
  form: &Rc<FormSession>,
  viewport: &Rc<Viewport>,
  desc: &FieldDesc,
  spec: RefSpec,
) -> (Row, Option<gtk::ToggleButton>) {
  let id = desc.id;
  let row = adw::ActionRow::builder().title(desc.label).subtitle(desc.hint).build();
  let tracker: Rc<RefCell<PickSet>> = Rc::default();
  let toggle = capture_toggle(form, viewport, &row, (id, spec), &tracker);
  let (menu, sync) = candidate_menu(form, id, spec);
  row.add_suffix(&menu);
  if let Some(toggle) = &toggle {
    row.add_suffix(toggle);
  }
  let (entries, refill) = entries_widget(form, viewport, id, spec.ordered);
  let entries_row = gtk::ListBoxRow::new();
  entries_row.set_child(Some(&entries));
  entries_row.set_activatable(false);
  entries_row.set_selectable(false);
  refill();
  let (target, hint, deselect) = (Rc::clone(form), desc.hint, Rc::clone(viewport));
  let (shown, shown_row) = (Rc::new(RefCell::new(target.values().refs(id).to_vec())), row.clone());
  let update = move |view: &FieldView| {
    let current = target.values().refs(id).to_vec();
    deselect_orphans(&deselect, &tracker, &current);
    if *shown.borrow() != current {
      refill();
      *shown.borrow_mut() = current;
    }
    sync();
    let missing = matches!(view.status, FieldStatus::Missing(_));
    set_css(&shown_row, "warning", missing);
    set_css(&shown_row, "error", matches!(view.status, FieldStatus::Error { .. }));
    shown_row.set_subtitle(&subtitle_of(view, hint));
  };
  let built = Row {
    id,
    rows: vec![row.clone().upcast(), entries_row.clone().upcast()],
    follow: vec![row.upcast(), entries_row.upcast()],
    update: Box::new(update),
  };
  (built, toggle)
}

/// A chip that was removed also leaves the viewport selection (so a click on its item selects it again).
fn deselect_orphans(viewport: &Viewport, tracker: &RefCell<PickSet>, current: &[RefValue]) {
  let gone = tracker.borrow_mut().orphans(current);
  if gone.is_empty() {
    return;
  }
  let store = viewport.selection();
  let remaining: Vec<SelectionItem> = store.items().into_iter().filter(|item| !gone.contains(item)).collect();
  store.set(remaining);
}

/// The line under a field: what is missing or wrong, else the hint that depends on the values, else the fixed hint.
fn subtitle_of(view: &FieldView, hint: &str) -> String {
  match &view.status {
    FieldStatus::Missing(text) => text.clone(),
    FieldStatus::Error { message, .. } => message.clone(),
    _ => view.hint.clone().unwrap_or_else(|| hint.to_string()),
  }
}

/// The widget that shows a field's references (chips, or the numbered entries of a list) and the function that fills it.
fn entries_widget(
  form: &Rc<FormSession>,
  viewport: &Rc<Viewport>,
  id: &'static str,
  ordered: bool,
) -> (gtk::Widget, Box<dyn Fn()>) {
  if ordered {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    list.set_margin_start(12);
    list.set_margin_end(8);
    list.set_margin_bottom(8);
    let (target, shown) = (Rc::clone(form), list.clone());
    return (list.upcast(), Box::new(move || fill_entries(&shown, &target, id)));
  }
  let flow = gtk::FlowBox::new();
  flow.set_selection_mode(gtk::SelectionMode::None);
  flow.set_homogeneous(false);
  flow.set_margin_start(12);
  flow.set_margin_end(12);
  flow.set_margin_bottom(8);
  let (target, shown, source) = (Rc::clone(form), flow.clone(), Rc::clone(viewport));
  (
    flow.upcast(),
    Box::new(move || fill_chips(&shown, &target, &source, id)),
  )
}

// ----- the panel -----

/// Whether the keyboard focus is inside a popover (a combo's list, the candidate list): Escape then closes the popover
/// and is not meant for the dialog. A popover is its own native surface whose keys normally do not pass through the
/// panel's controller; this checks the focus anyway so that the rule does not depend on that detail.
fn focus_in_popover(controller: &gtk::EventControllerKey) -> bool {
  controller
    .widget()
    .and_then(|widget| widget.root())
    .and_then(|root| root.focus())
    .is_some_and(|focus| focus.ancestor(gtk::Popover::static_type()).is_some() || focus.is::<gtk::Popover>())
}

fn header(form: &FormSession) -> gtk::Box {
  let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
  header.append(&gtk::Image::from_icon_name(form.icon()));
  let label = gtk::Label::new(Some(&form.heading()));
  label.add_css_class("title-3");
  label.set_xalign(0.0);
  header.append(&label);
  header
}

fn buttons(form: &Rc<FormSession>) -> (gtk::Box, gtk::Button) {
  let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
  bar.set_halign(gtk::Align::End);
  let cancel = gtk::Button::with_label("Cancel");
  let ok = gtk::Button::with_label("OK");
  ok.add_css_class("suggested-action");
  let target = Rc::clone(form);
  cancel.connect_clicked(move |_| target.request(Request::Cancel));
  let target = Rc::clone(form);
  ok.connect_clicked(move |_| target.request(Request::Confirm));
  bar.append(&cancel);
  bar.append(&ok);
  (bar, ok)
}

impl FormPanel {
  pub fn new(form: &Rc<FormSession>, viewport: &Rc<Viewport>) -> Rc<Self> {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 12);
    widget.set_margin_top(12);
    widget.set_margin_bottom(12);
    widget.set_margin_start(12);
    widget.set_margin_end(12);
    widget.append(&header(form));
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    widget.append(&status);
    let group = adw::PreferencesGroup::new();
    let mut rows = Vec::new();
    let mut captures = Vec::new();
    for desc in form.descs() {
      let (row, toggle) = build_row(form, viewport, desc);
      for widget in &row.rows {
        group.add(widget);
      }
      rows.push(row);
      captures.extend(toggle.map(|toggle| (desc.id, toggle)));
    }
    widget.append(&group);
    let (bar, ok) = buttons(form);
    widget.append(&bar);
    let panel = Rc::new(Self {
      widget,
      form: Rc::clone(form),
      rows,
      status,
      ok,
      captures,
    });
    panel.watch_keys();
    let weak = Rc::downgrade(&panel);
    form.connect(move || {
      if let Some(panel) = weak.upgrade() {
        panel.update();
      }
    });
    panel.update();
    panel
  }

  /// Esc in a field cancels the dialog.
  fn watch_keys(&self) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let form = Rc::clone(&self.form);
    keys.connect_key_pressed(move |controller, key, _, _| {
      if key == gtk::gdk::Key::Escape && !focus_in_popover(controller) {
        form.request(Request::Cancel);
        glib::Propagation::Stop
      } else {
        glib::Propagation::Proceed
      }
    });
    self.widget.add_controller(keys);
  }

  /// Puts the cursor in the first expression field so the user can type at once.
  pub fn focus_first_entry(&self) {
    let entry = self
      .rows
      .iter()
      .find_map(|row| row.rows.first()?.clone().downcast::<adw::EntryRow>().ok());
    if let Some(entry) = entry {
      entry.grab_focus();
    }
  }

  /// Draws the state of the form: values, errors, preview status, the OK button.
  pub fn update(&self) {
    let view = self.form.view();
    for row in &self.rows {
      let Some(field) = view.fields.iter().find(|field| field.id == row.id) else {
        continue;
      };
      for widget in &row.follow {
        widget.set_visible(field.visible);
      }
      (row.update)(field);
    }
    self.ok.set_sensitive(view.can_confirm);
    self.show_status(&view.preview, view.problem.as_deref());
  }

  fn show_status(&self, preview: &PreviewStatus, problem: Option<&str>) {
    let (text, error) = match (preview, problem) {
      (PreviewStatus::Failed(message), _) => (message.as_str(), true),
      (_, Some(message)) => (message, true),
      (PreviewStatus::Pending | PreviewStatus::Running, _) => ("Updating the preview\u{2026}", false),
      (PreviewStatus::Ready, _) => ("The preview is shown in the viewport.", false),
      (PreviewStatus::Idle, _) => ("", false),
    };
    self.status.set_text(text);
    self.status.set_visible(!text.is_empty());
    set_css(&self.status, "error", error);
    set_css(&self.status, "dim-label", !error);
  }

  /// Ends select mode of every reference field (restores the viewport's pick filter).
  pub fn dispose(&self) {
    for (_, toggle) in &self.captures {
      toggle.set_active(false);
    }
  }

  /// Switches the select mode of a reference field on or off, as the toggle button does (for the smoke run).
  pub fn set_select(&self, field: &str, on: bool) -> bool {
    let Some((_, toggle)) = self.captures.iter().find(|(id, _)| *id == field) else {
      return false;
    };
    toggle.set_active(on);
    true
  }

  /// The "Select" toggle of a reference field, to be clicked with a real pointer (for the smoke run).
  pub fn select_toggle(&self, field: &str) -> Option<gtk::ToggleButton> {
    let found = self.captures.iter().find(|(id, _)| *id == field);
    found.map(|(_, toggle)| toggle.clone())
  }

  /// The text of the status line (for the smoke run).
  pub fn status_text(&self) -> String {
    self.status.text().to_string()
  }

  /// Whether the OK button can be pressed (for the smoke run).
  pub fn ok_enabled(&self) -> bool {
    self.ok.is_sensitive()
  }

  /// The session behind the panel.
  pub fn form(&self) -> Rc<FormSession> {
    Rc::clone(&self.form)
  }

  /// Presses OK (for the smoke run).
  pub fn press_ok(&self) {
    self.ok.emit_clicked();
  }

  /// The entry of an expression field (for the smoke run).
  pub fn entry(&self, id: &str) -> Option<adw::EntryRow> {
    let row = self.rows.iter().find(|row| row.id == id)?;
    row.rows.first()?.clone().downcast::<adw::EntryRow>().ok()
  }
}

fn build_row(form: &Rc<FormSession>, viewport: &Rc<Viewport>, desc: &FieldDesc) -> (Row, Option<gtk::ToggleButton>) {
  match &desc.kind {
    FieldKind::Expression(_) => (expression_row(form, desc), None),
    FieldKind::Bool => (switch_row(form, desc), None),
    FieldKind::Choice(names) => (choice_row(form, desc, names), None),
    FieldKind::Reference { kind, multiple } => reference_row(
      form,
      viewport,
      desc,
      RefSpec {
        kind: *kind,
        multiple: *multiple,
        ordered: false,
      },
    ),
    FieldKind::OptionalRefs(kind) => reference_row(
      form,
      viewport,
      desc,
      RefSpec {
        kind: *kind,
        multiple: true,
        ordered: false,
      },
    ),
    FieldKind::List { kind, .. } => reference_row(
      form,
      viewport,
      desc,
      RefSpec {
        kind: *kind,
        multiple: true,
        ordered: true,
      },
    ),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_model::document::BodyId;

  #[test]
  fn toggling_a_single_reference_replaces_and_a_multiple_one_adds() {
    let (a, b) = (RefValue::Body(BodyId(1)), RefValue::Body(BodyId(2)));
    assert_eq!(toggled(std::slice::from_ref(&a), &b, true, false), vec![b.clone()]);
    assert_eq!(
      toggled(std::slice::from_ref(&a), &b, true, true),
      vec![a.clone(), b.clone()]
    );
    assert_eq!(toggled(&[a.clone(), b.clone()], &a, false, true), vec![b]);
    assert!(toggled(std::slice::from_ref(&a), &a, false, false).is_empty());
  }
}
