//! The audit's bookkeeping: what is probed, what counts as a driven or not drivable function, and the report lines.
//!
//! The launched window is held by nothing but the application. The `Probe` keeps only weak references, to read the
//! document, the camera and the tool state after an action; every drive goes through a window action or a widget.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::gio::prelude::ActionGroupExt;

use crate::browser::Browser;
use crate::files::Files;
use crate::measure::tool::MeasureTool;
use crate::properties::PropertiesPanel;
use crate::session::Session;
use crate::smoke::SmokeReport;
use crate::timeline::Timeline;
use crate::tools::ui::ToolsUi;
use crate::transfer::Transfer;
use crate::viewport::widget::Viewport;
use crate::window::Shell;

/// Weak handles to the parts of the launched window. Nothing here keeps anything alive.
pub struct Probe {
  session: Weak<Session>,
  viewport: Weak<Viewport>,
  tools: Weak<ToolsUi>,
  files: Option<Weak<Files>>,
  transfer: Weak<Transfer>,
  timeline: Weak<Timeline>,
  browser: Weak<Browser>,
  measure: Weak<MeasureTool>,
  properties: Weak<PropertiesPanel>,
}

impl Probe {
  pub fn of(shell: &Shell) -> Self {
    Self {
      session: Rc::downgrade(&shell.session),
      viewport: Rc::downgrade(&shell.viewport),
      tools: Rc::downgrade(&shell.tools),
      files: shell.files.as_ref().map(Rc::downgrade),
      transfer: Rc::downgrade(&shell.transfer),
      timeline: Rc::downgrade(&shell.timeline),
      browser: Rc::downgrade(&shell.browser_panel),
      measure: Rc::downgrade(&shell.measure),
      properties: Rc::downgrade(&shell.properties_panel),
    }
  }

  /// Whether every part is still alive (a dropped shell would leave none of them).
  pub fn alive(&self) -> bool {
    self.session.upgrade().is_some()
      && self.viewport.upgrade().is_some()
      && self.tools.upgrade().is_some()
      && self.transfer.upgrade().is_some()
      && self.timeline.upgrade().is_some()
      && self.browser.upgrade().is_some()
      && self.measure.upgrade().is_some()
      && self.properties.upgrade().is_some()
      && self.files.as_ref().is_none_or(|files| files.upgrade().is_some())
  }

  pub fn session(&self) -> Rc<Session> {
    self.session.upgrade().expect("the launched shell is alive")
  }

  pub fn viewport(&self) -> Rc<Viewport> {
    self.viewport.upgrade().expect("the launched shell is alive")
  }

  pub fn tools(&self) -> Rc<ToolsUi> {
    self.tools.upgrade().expect("the launched shell is alive")
  }

  pub fn files(&self) -> Rc<Files> {
    self
      .files
      .as_ref()
      .and_then(Weak::upgrade)
      .expect("the launched shell has file handling")
  }

  pub fn transfer(&self) -> Rc<Transfer> {
    self.transfer.upgrade().expect("the launched shell is alive")
  }

  pub fn timeline(&self) -> Rc<Timeline> {
    self.timeline.upgrade().expect("the launched shell is alive")
  }

  pub fn browser(&self) -> Rc<Browser> {
    self.browser.upgrade().expect("the launched shell is alive")
  }

  pub fn measure(&self) -> Rc<MeasureTool> {
    self.measure.upgrade().expect("the launched shell is alive")
  }

  pub fn properties(&self) -> Rc<PropertiesPanel> {
    self.properties.upgrade().expect("the launched shell is alive")
  }
}

/// The report of the audit with the list of functions it drove or could not drive.
pub struct Audit {
  pub app: adw::Application,
  pub window: adw::ApplicationWindow,
  pub probe: Probe,
  report: RefCell<SmokeReport>,
  driven: RefCell<BTreeSet<String>>,
  skipped: RefCell<BTreeMap<String, String>>,
}

impl Audit {
  pub fn new(app: &adw::Application, window: adw::ApplicationWindow, probe: Probe) -> Rc<Self> {
    Rc::new(Self {
      app: app.clone(),
      window,
      probe,
      report: RefCell::default(),
      driven: RefCell::default(),
      skipped: RefCell::default(),
    })
  }

  /// A checked effect of the function `id`.
  pub fn ran(&self, id: &str, what: &str, ok: bool) {
    self.driven.borrow_mut().insert(id.to_string());
    if std::env::var_os("DAIDALOS_AUDIT_TRACE").is_some() {
      eprintln!("audit: {} {id}: {what}", if ok { "ok  " } else { "FAIL" });
    }
    self.report.borrow_mut().check(&format!("{id}: {what}"), ok);
  }

  /// A function that cannot be driven here, and why.
  pub fn cannot(&self, id: &str, why: &str) {
    self.skipped.borrow_mut().insert(id.to_string(), why.to_string());
  }

  pub fn is_covered(&self, id: &str) -> bool {
    let with_target = format!("{id}::");
    self
      .driven
      .borrow()
      .iter()
      .any(|done| done == id || done.starts_with(&with_target))
      || self.skipped.borrow().contains_key(id)
  }

  /// Activates a window action (or `app.` action) by its full name, as a menu item or accelerator does.
  pub fn act(&self, name: &str, parameter: Option<&gtk::glib::Variant>) {
    match name.split_once('.') {
      Some(("app", action)) => ActionGroupExt::activate_action(&self.app, action, parameter),
      Some(("win", action)) => ActionGroupExt::activate_action(&self.window, action, parameter),
      _ => ActionGroupExt::activate_action(&self.window, name, parameter),
    }
  }

  pub fn is_enabled(&self, name: &str) -> bool {
    let action = name.strip_prefix("win.").unwrap_or(name);
    self
      .window
      .lookup_action(action)
      .is_some_and(|action| action.is_enabled())
  }

  pub fn bool_state(&self, name: &str) -> Option<bool> {
    let action = name.strip_prefix("win.").unwrap_or(name);
    self.window.action_state(action).and_then(|state| state.get::<bool>())
  }

  pub fn string_state(&self, name: &str) -> Option<String> {
    let action = name.strip_prefix("win.").unwrap_or(name);
    self
      .window
      .action_state(action)
      .and_then(|state| state.str().map(str::to_string))
  }

  /// The names of every window action, with `win.` in front.
  pub fn window_actions(&self) -> Vec<String> {
    ActionGroupExt::list_actions(&self.window)
      .iter()
      .map(|name| format!("win.{name}"))
      .collect()
  }

  pub fn passed(&self) -> bool {
    self.report.borrow().passed()
  }

  /// The report text with the coverage summary in front of the verdict.
  pub fn render(&self) -> String {
    let mut text = self.report.borrow().render();
    let verdict = text.rfind("smoke: ").unwrap_or(text.len());
    let verdict_text = text.split_off(verdict);
    text.push_str(&format!(
      "audit: {} functions driven, {} not drivable\n",
      self.driven.borrow().len(),
      self.skipped.borrow().len()
    ));
    for (id, why) in self.skipped.borrow().iter() {
      text.push_str(&format!("audit: not drivable: {id}: {why}\n"));
    }
    text.push_str(&verdict_text);
    text
  }
}
