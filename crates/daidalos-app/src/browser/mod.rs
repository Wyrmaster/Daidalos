//! The browser panel (AC-8.1): bodies, sketches, construction geometry and parameters in a `GtkListView` over a
//! `GListStore`, so only the rows on screen have widgets. Rows come from `rows.rs`; the session and the viewport
//! selection are followed in both directions; rows are renamed in place (double click or F2), hidden with their eye, and
//! have a context menu (rename, show only, suppress, delete).

pub(crate) mod actions;
mod drops;
mod groups;
mod picks;
mod rename;
mod row_widget;
pub mod rows;
#[cfg(test)]
mod tests_attack;
mod tree;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use adw::prelude::*;
use daidalos_model::document::{GroupId, GroupItem, StepId};
use gtk::{gio, glib};

use self::rename::{Editing, Outcome};
use self::row_widget::RowWidget;
use self::rows::{Collapsed, Row, build_rows};
use crate::session::{Change, Group, RowKey, Session, ViewState};
use crate::viewport::selection::{SelectionEvent, SelectionItem, SelectionStore};

/// Says whether a step has an edit dialog.
type Editable = Box<dyn Fn(StepId) -> bool>;

/// What the text of a drag of rows names (for the smoke tests).
pub fn drag_carries(text: &str) -> Vec<String> {
  drops::carried(text)
}

/// A row as the list holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
  pub row: Row,
  pub edit: Option<Editing>,
}

pub struct Browser {
  pub widget: gtk::Stack,
  pub(crate) list: gtk::ListView,
  store: gio::ListStore,
  selection: gtk::MultiSelection,
  session: Rc<Session>,
  viewport: Rc<SelectionStore>,
  entries: RefCell<Vec<Entry>>,
  collapsed: RefCell<Collapsed>,
  /// The rows the list had selected after the last sync (what a new selection is compared with, see `picks`).
  last_keys: RefCell<Vec<RowKey>>,
  editing: RefCell<Option<Editing>>,
  /// Greater than zero while one side of the selection sync writes to the other.
  syncing: Cell<u32>,
  widgets: RefCell<HashMap<usize, Rc<RowWidget>>>,
  popover: gtk::PopoverMenu,
  target: RefCell<Option<RowKey>>,
  last_view: RefCell<ViewState>,
  /// Whether a step has a dialog that edits it (the tools decide); the context menu then offers "Edit".
  editable: RefCell<Option<Editable>>,
}

fn empty_page() -> gtk::Widget {
  let page = adw::StatusPage::builder()
    .icon_name("view-list-symbolic")
    .title("No Bodies Yet")
    .description("Bodies, sketches and parameters will be listed here.")
    .build();
  page.add_css_class("compact");
  gtk::ScrolledWindow::builder()
    .hscrollbar_policy(gtk::PolicyType::Never)
    .child(&page)
    .build()
    .upcast()
}

fn list_item(object: &glib::Object) -> Option<&gtk::ListItem> {
  object.downcast_ref::<gtk::ListItem>()
}

fn item_id(item: &gtk::ListItem) -> usize {
  glib::object::ObjectType::as_ptr(item) as usize
}

fn entry_of(item: &gtk::ListItem) -> Option<Entry> {
  let object = item.item()?.downcast::<glib::BoxedAnyObject>().ok()?;
  let entry = object.borrow::<Entry>().clone();
  Some(entry)
}

impl Browser {
  pub fn new(session: &Rc<Session>, viewport: &Rc<SelectionStore>) -> Rc<Self> {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let selection = gtk::MultiSelection::new(Some(store.clone()));
    let list = gtk::ListView::new(Some(selection.clone()), None::<gtk::ListItemFactory>);
    let browser = Rc::new(Self {
      widget: gtk::Stack::new(),
      list,
      store,
      selection,
      session: Rc::clone(session),
      viewport: Rc::clone(viewport),
      entries: RefCell::default(),
      collapsed: RefCell::default(),
      last_keys: RefCell::default(),
      editing: RefCell::default(),
      syncing: Cell::new(0),
      widgets: RefCell::default(),
      popover: gtk::PopoverMenu::from_model(None::<&gio::MenuModel>),
      target: RefCell::default(),
      last_view: RefCell::new(session.view()),
      editable: RefCell::default(),
    });
    browser.build();
    browser
  }

  /// Tells the browser which steps have an edit dialog.
  pub fn set_editable(&self, editable: impl Fn(StepId) -> bool + 'static) {
    *self.editable.borrow_mut() = Some(Box::new(editable));
  }

  fn build(self: &Rc<Self>) {
    self.list.set_factory(Some(&self.factory()));
    self.list.set_single_click_activate(false);
    self.list.add_css_class("navigation-sidebar");
    let scrolled = gtk::ScrolledWindow::builder()
      .hscrollbar_policy(gtk::PolicyType::Never)
      .vexpand(true)
      .child(&self.list)
      .build();
    scrolled.add_css_class("daidalos-sidebar");
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&self.group_bar());
    page.append(&scrolled);
    self.widget.add_named(&page, Some("list"));
    self.widget.add_named(&empty_page(), Some("empty"));
    self.popover.set_parent(&self.widget);
    self.popover.set_has_arrow(false);
    self.popover.set_halign(gtk::Align::Start);
    let popover = self.popover.clone();
    self.widget.connect_destroy(move |_| popover.unparent());
    actions::install(self);
    self.connect_signals();
    self.refresh();
  }

  /// The strip above the list with the New group button.
  fn group_bar(self: &Rc<Self>) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_start(6);
    bar.set_margin_end(6);
    bar.set_margin_top(4);
    bar.set_margin_bottom(4);
    let button = gtk::Button::builder()
      .icon_name("folder-new-symbolic")
      .label("New group")
      .tooltip_text("Collect the picked bodies or sketches in a new group")
      .build();
    button.add_css_class("flat");
    let weak = Rc::downgrade(self);
    button.connect_clicked(move |_| {
      if let Some(browser) = weak.upgrade() {
        browser.new_group();
      }
    });
    bar.append(&button);
    bar
  }

  fn connect_signals(self: &Rc<Self>) {
    let weak = Rc::downgrade(self);
    self.selection.connect_selection_changed(move |_, _, _| {
      if let Some(browser) = weak.upgrade() {
        browser.selection_changed();
      }
    });
    let weak = Rc::downgrade(self);
    self.session.connect(move |session, change| {
      if let Some(browser) = weak.upgrade() {
        browser.session_changed(session, change);
      }
    });
    let weak = Rc::downgrade(self);
    self.viewport.connect(move |_, event| {
      if let Some(browser) = weak.upgrade().filter(|_| event == SelectionEvent::Selection) {
        browser.viewport_changed();
      }
    });
    let weak = Rc::downgrade(self);
    self.list.connect_activate(move |_, position| {
      if let Some(browser) = weak.upgrade() {
        browser.activated(position);
      }
    });
    actions::install_keys(self);
  }

  /// What the rows need from a change: nothing for a rebuild's progress, only the highlight when just the focused row
  /// changed, a new list otherwise.
  fn session_changed(&self, session: &Session, change: Change) {
    match change {
      Change::Rebuild | Change::Saved => {}
      Change::View => {
        let view = session.view();
        let same_rows = self.last_view.borrow().same_rows(&view);
        *self.last_view.borrow_mut() = view;
        if same_rows {
          self.sync_selection();
        } else {
          self.refresh();
        }
      }
      _ => self.refresh(),
    }
  }

  fn factory(self: &Rc<Self>) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let weak = Rc::downgrade(self);
    factory.connect_setup(move |_, object| {
      if let (Some(item), Some(browser)) = (list_item(object), weak.upgrade()) {
        let widget = RowWidget::new(&Rc::downgrade(&browser));
        item.set_child(Some(&widget.root));
        browser.widgets.borrow_mut().insert(item_id(item), widget);
      }
    });
    let weak = Rc::downgrade(self);
    factory.connect_bind(move |_, object| {
      if let (Some(item), Some(browser)) = (list_item(object), weak.upgrade()) {
        browser.bind_item(item);
      }
    });
    let weak = Rc::downgrade(self);
    factory.connect_unbind(move |_, object| {
      if let (Some(item), Some(browser)) = (list_item(object), weak.upgrade()) {
        let widget = browser.widgets.borrow().get(&item_id(item)).cloned();
        widget.inspect(|widget| widget.unbind());
      }
    });
    let weak = Rc::downgrade(self);
    factory.connect_teardown(move |_, object| {
      if let (Some(item), Some(browser)) = (list_item(object), weak.upgrade()) {
        browser.widgets.borrow_mut().remove(&item_id(item));
      }
    });
    factory
  }

  fn bind_item(&self, item: &gtk::ListItem) {
    let widget = self.widgets.borrow().get(&item_id(item)).cloned();
    if let (Some(widget), Some(entry)) = (widget, entry_of(item)) {
      let selectable = !matches!(entry.row.key, RowKey::Group(_));
      item.set_selectable(selectable);
      widget.bind(&entry);
    }
  }

  // ----- the rows -----

  /// Builds the rows again and updates the list: rows that did not change stay as they are.
  pub fn refresh(&self) {
    let snapshot = self.session.snapshot();
    let rows = build_rows(&snapshot, &self.collapsed.borrow());
    let editing = self.editing.borrow().clone();
    let entries: Vec<Entry> = rows
      .into_iter()
      .map(|row| {
        let edit = editing.clone().filter(|edit| edit.key == row.key);
        Entry { row, edit }
      })
      .collect();
    let empty = entries.is_empty();
    self.apply(entries);
    self.widget.set_visible_child_name(if empty { "empty" } else { "list" });
    self.sync_selection();
  }

  /// Changes the list to `entries` by replacing only the rows between the common start and the common end, so the rows
  /// that stay keep their widgets, the scroll position and their selection.
  fn apply(&self, entries: Vec<Entry>) {
    let old = self.entries.replace(entries.clone());
    let start = old.iter().zip(&entries).take_while(|(a, b)| a == b).count();
    let end = old[start..]
      .iter()
      .rev()
      .zip(entries[start..].iter().rev())
      .take_while(|(a, b)| a == b)
      .count();
    let (removed, added) = (old.len() - start - end, entries.len() - start - end);
    if removed == 0 && added == 0 {
      return;
    }
    // New objects, not changed ones: the list view keeps the widget of an item that stays the same object and would not
    // bind it again.
    let objects: Vec<glib::BoxedAnyObject> = entries[start..start + added]
      .iter()
      .cloned()
      .map(glib::BoxedAnyObject::new)
      .collect();
    // The list may report a changed selection while rows go; that is not the owner's pick, and `sync_selection` (called
    // by `refresh` right after) sets the selection from the viewport and refreshes `last_keys`.
    self.writing(|| self.store.splice(start as u32, removed as u32, &objects));
  }

  fn replace_entry(&self, index: u32, entry: Entry) {
    if let Some(object) = self
      .store
      .item(index)
      .and_then(|item| item.downcast::<glib::BoxedAnyObject>().ok())
    {
      *object.borrow_mut::<Entry>() = entry;
    }
  }

  /// The titles of the rows in the list, top to bottom.
  pub fn titles(&self) -> Vec<String> {
    self
      .entries
      .borrow()
      .iter()
      .map(|entry| entry.row.title.clone())
      .collect()
  }

  /// What the widgets of the rows on screen show (name, eye icon), for the smoke test: it catches a list that did not
  /// bind a changed row again.
  pub fn shown(&self) -> Vec<(String, Option<String>)> {
    self
      .widgets
      .borrow()
      .values()
      .filter(|widget| widget.key().is_some())
      .map(|widget| widget.shown())
      .collect()
  }

  /// The row for `key`, as listed now.
  pub fn row(&self, key: &RowKey) -> Option<Row> {
    self
      .entries
      .borrow()
      .iter()
      .find(|entry| entry.row.key == *key)
      .map(|entry| entry.row.clone())
  }

  /// Picks a row as a click on it would.
  pub fn pick_row(&self, key: &RowKey) {
    if let Some(position) = self.index_of(key) {
      self.selection.select_item(position as u32, true);
    }
  }

  /// Picks several rows at once, as Ctrl+clicks on them would (for the smoke tests).
  pub fn pick_rows(&self, keys: &[RowKey]) {
    let wanted = gtk::Bitset::new_empty();
    keys.iter().filter_map(|key| self.index_of(key)).for_each(|position| {
      wanted.add(position as u32);
    });
    let all = gtk::Bitset::new_range(0, self.entries.borrow().len() as u32);
    self.selection.set_selection(&wanted, &all);
  }

  fn index_of(&self, key: &RowKey) -> Option<usize> {
    self.entries.borrow().iter().position(|entry| entry.row.key == *key)
  }

  // ----- selection -----

  pub fn selected_keys(&self) -> Vec<RowKey> {
    let bits = self.selection.selection();
    let entries = self.entries.borrow();
    (0..bits.size())
      .filter_map(|nth| entries.get(bits.nth(nth as u32) as usize))
      .map(|entry| entry.row.key.clone())
      .collect()
  }

  /// The rows that stand for what the viewport has selected (the body of every selected item) and the focused row.
  fn wanted_keys(&self) -> Vec<RowKey> {
    let mut keys: Vec<RowKey> = Vec::new();
    for item in self.viewport.items() {
      let key = match item {
        SelectionItem::Sketch { sketch } => Some(RowKey::Step(StepId(sketch))),
        other => other.body().map(RowKey::Body),
      };
      if let Some(key) = key.filter(|key| !keys.contains(key)) {
        keys.push(key);
      }
    }
    keys.extend(self.full_groups(&keys));
    keys.extend(self.session.view().focus);
    keys
  }

  /// The groups whose whole content is picked in the viewport: their rows show as picked.
  fn full_groups(&self, keys: &[RowKey]) -> Vec<RowKey> {
    let document = self.session.document();
    if document.groups().is_empty() {
      return Vec::new();
    }
    let selected: BTreeSet<GroupItem> = keys
      .iter()
      .filter_map(|key| match key {
        RowKey::Body(id) => Some(GroupItem::Body(*id)),
        RowKey::Step(id) => Some(GroupItem::Sketch(*id)),
        _ => None,
      })
      .collect();
    picks::fully_selected(&document, &selected)
      .into_iter()
      .map(RowKey::UserGroup)
      .collect()
  }

  /// Makes the list selection show `wanted_keys`.
  pub fn sync_selection(&self) {
    let positions: Vec<usize> = self.wanted_keys().iter().filter_map(|key| self.index_of(key)).collect();
    let wanted = gtk::Bitset::new_empty();
    for position in &positions {
      wanted.add(*position as u32);
    }
    let all = gtk::Bitset::new_range(0, self.entries.borrow().len() as u32);
    self.writing(|| {
      self.selection.set_selection(&wanted, &all);
    });
    *self.last_keys.borrow_mut() = self.selected_keys();
  }

  fn writing<R>(&self, write: impl FnOnce() -> R) -> R {
    /// Counts one write while it lives, also when `write` panics.
    struct Writing<'a>(&'a Cell<u32>);
    impl Drop for Writing<'_> {
      fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
      }
    }
    self.syncing.set(self.syncing.get() + 1);
    let _guard = Writing(&self.syncing);
    write()
  }

  /// The user picked rows: bodies become the viewport selection (a group of bodies stands for all its bodies, nested
  /// ones included, so every tool takes them), any other row the focus of the properties panel.
  fn selection_changed(&self) {
    if self.syncing.get() > 0 {
      return;
    }
    let keys = self.selected_keys();
    let before = self.last_keys.borrow().clone();
    let exists = |key: &RowKey| self.index_of(key).is_some();
    let picked = picks::picked_with_history(&self.session.document(), (&before, &keys), &exists);
    // Rows that are not bodies stay selected next to bodies (Ctrl+click): the first is the focus of the properties.
    self.writing(|| {
      if picked.items.is_empty() {
        self.viewport.clear();
      } else {
        self.viewport.set(picked.items);
      }
      self.session.set_focus(picked.focus);
    });
    self.sync_selection();
  }

  /// The viewport selection changed: highlight the rows, and let a selection there win over the focused row.
  fn viewport_changed(&self) {
    if self.syncing.get() > 0 {
      return;
    }
    if !self.viewport.is_empty() {
      self.writing(|| self.session.set_focus(None));
    }
    self.sync_selection();
    let first = self.wanted_keys().iter().find_map(|key| self.index_of(key));
    if let Some(position) = first {
      self.list.scroll_to(position as u32, gtk::ListScrollFlags::NONE, None);
    }
  }

  // ----- clicks and keys on rows -----

  /// Enter on a header row opens or closes the group; on another row it starts renaming.
  fn activated(&self, position: u32) {
    let key = self
      .entries
      .borrow()
      .get(position as usize)
      .map(|entry| entry.row.key.clone());
    match key {
      Some(RowKey::Group(group)) => self.toggle_group(group),
      Some(RowKey::UserGroup(id)) => self.toggle_user_group(id),
      Some(key) => self.begin_rename(&key),
      None => {}
    }
  }

  pub fn row_pressed(&self, key: &RowKey, presses: i32) {
    match (key, presses) {
      (RowKey::Group(group), 1) => self.toggle_group(*group),
      (RowKey::Group(_), _) | (_, 1) => {}
      (RowKey::UserGroup(_), _) => self.begin_rename(key),
      (RowKey::Step(step), _) if self.is_editable_sketch(*step) => {
        let _ = self.widget.activate_action("win.edit-step", Some(&step.0.to_variant()));
      }
      (key, _) => self.begin_rename(key),
    }
  }

  /// A sketch row opens the sketch on a double click (rename is in the menu and on F2).
  fn is_editable_sketch(&self, step: StepId) -> bool {
    let is_sketch = self
      .session
      .document()
      .step(step)
      .is_some_and(|found| matches!(found.kind, daidalos_model::document::StepKind::Sketch(_)));
    is_sketch && self.editable.borrow().as_ref().is_some_and(|editable| editable(step))
  }

  fn toggle_group(&self, group: Group) {
    {
      let mut collapsed = self.collapsed.borrow_mut();
      if !collapsed.sections.remove(&group) {
        collapsed.sections.insert(group);
      }
    }
    self.refresh();
  }

  /// Opens or closes a group of the owner.
  fn toggle_user_group(&self, id: GroupId) {
    {
      let mut collapsed = self.collapsed.borrow_mut();
      if !collapsed.groups.remove(&id) {
        collapsed.groups.insert(id);
      }
    }
    self.refresh();
  }

  /// A click on the arrow of a group of the owner opens or closes it.
  pub fn arrow_pressed(&self, key: &RowKey) {
    if let RowKey::UserGroup(id) = key {
      self.toggle_user_group(*id);
    }
  }

  pub fn toggle_eye(&self, key: &RowKey) {
    let visible = self.session.is_visible(key);
    self.session.set_visible(key, !visible);
  }

  // ----- renaming -----

  pub fn begin_rename(&self, key: &RowKey) {
    if !key.can_rename() {
      return;
    }
    let Some(text) = self.session.name_of(key) else {
      return;
    };
    *self.editing.borrow_mut() = Some(Editing::new(key.clone(), text));
    self.refresh();
  }

  /// F2: renames the selected row.
  pub fn rename_selected(&self) {
    if let Some(key) = self.selected_keys().first() {
      self.begin_rename(key);
    }
  }

  /// The field of the row being renamed changed. Returns the problem to show (`None` when this is not the row being
  /// renamed, `Some(None)` when the name is fine).
  pub fn edit_changed(&self, key: &RowKey, text: &str) -> Option<Option<String>> {
    let error = {
      let mut editing = self.editing.borrow_mut();
      let edit = editing.as_mut().filter(|edit| edit.key == *key)?;
      if edit.text == text {
        return Some(edit.error.clone());
      }
      edit.text = text.to_string();
      edit.error = self.session.check_rename(key, text).err();
      edit.error.clone()
    };
    self.store_edit();
    Some(error)
  }

  /// Copies the state of the rename into the list entry, without telling the list (the field keeps its focus).
  fn store_edit(&self) {
    let editing = self.editing.borrow().clone();
    let Some(index) = editing.as_ref().and_then(|edit| self.index_of(&edit.key)) else {
      return;
    };
    let entry = {
      let mut entries = self.entries.borrow_mut();
      entries[index].edit = editing;
      entries[index].clone()
    };
    self.replace_entry(index as u32, entry);
  }

  fn editing_widget(&self) -> Option<Rc<RowWidget>> {
    let key = self.editing.borrow().as_ref().map(|edit| edit.key.clone())?;
    self
      .widgets
      .borrow()
      .values()
      .find(|widget| widget.key().as_ref() == Some(&key))
      .cloned()
  }

  /// Enter in the field: renames, or keeps the field open with the problem under it.
  pub fn commit_rename(&self) {
    let Some(edit) = self.editing.borrow().clone() else {
      return;
    };
    match self.session.rename(&edit.key, &edit.text) {
      Ok(()) => {
        *self.editing.borrow_mut() = None;
        self.refresh();
      }
      Err(error) => {
        if let Some(editing) = self.editing.borrow_mut().as_mut() {
          editing.error = Some(error.0.clone());
        }
        self.store_edit();
        self
          .editing_widget()
          .inspect(|widget| widget.show_error(Some(&error.0)));
      }
    }
  }

  /// Escape in the field: the rename is dropped.
  pub fn cancel_rename(&self) {
    let outcome = self.editing.borrow().as_ref().map(Editing::escape);
    self.finish_rename(outcome);
    self.list.grab_focus();
  }

  /// The field lost the focus: a name that passes the checks is kept, an invalid one is dropped; losing the focus
  /// because the window was deactivated changes nothing.
  pub fn focus_left_rename(&self) {
    let active = self
      .widget
      .root()
      .and_downcast::<gtk::Window>()
      .is_none_or(|window| window.is_active());
    let outcome = self.editing.borrow().as_ref().map(|edit| edit.focus_lost(active));
    self.finish_rename(outcome);
  }

  fn finish_rename(&self, outcome: Option<Outcome>) {
    match outcome {
      Some(Outcome::Commit) => self.commit_rename(),
      Some(Outcome::Cancel) => {
        self.editing.borrow_mut().take();
        self.refresh();
      }
      Some(Outcome::Stay) | None => {}
    }
  }
}
