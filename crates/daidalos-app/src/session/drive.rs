//! The GTK side of a session: a timer that polls the rebuild while one runs, loading a demo off the UI thread, and
//! feeding the viewport from the session.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;

use super::{Change, Session};
use crate::viewport::demo;
use crate::viewport::widget::Viewport;

/// How often a running rebuild is looked at.
const POLL_EVERY: Duration = Duration::from_millis(30);

/// Polls the session's rebuilds from the main loop: a timer runs while a rebuild runs or waits, and starts again with the
/// next one.
pub fn follow_rebuilds(session: &Rc<Session>) {
  let running = Rc::new(Cell::new(false));
  let weak = Rc::downgrade(session);
  session.connect(move |session, _| {
    if running.get() || !session.is_rebuilding() {
      return;
    }
    running.set(true);
    let (running, weak) = (Rc::clone(&running), weak.clone());
    glib::timeout_add_local(POLL_EVERY, move || {
      let busy = weak.upgrade().is_some_and(|session| session.poll());
      running.set(busy);
      glib::ControlFlow::from(busy)
    });
  });
}

/// Builds the named demo off the UI thread and loads it into the session.
pub fn load_demo(session: &Rc<Session>, name: &str) {
  let (session, name) = (Rc::clone(session), name.to_string());
  glib::spawn_future_local(async move {
    match crate::workers::blocking(move || demo::build_demo_with_engine(&name)).await {
      Ok(Ok((model, engine))) => session.load_built(engine, model),
      Ok(Err(error)) => eprintln!("daidalos: {error}"),
      Err(_) => eprintln!("daidalos: the demo could not be built"),
    }
  });
}

/// Shows the session's model in the viewport and keeps hidden bodies hidden.
pub fn feed_viewport(session: &Rc<Session>, viewport: &Rc<Viewport>) {
  let viewport = Rc::clone(viewport);
  session.connect(move |session, change| match change {
    Change::Model => {
      viewport.set_hidden_bodies(session.hidden_bodies());
      if let Some(model) = session.model() {
        if session.take_just_loaded() {
          viewport.fit_next_model();
        }
        viewport.show_model(model);
      }
    }
    Change::View | Change::Document => viewport.set_hidden_bodies(session.hidden_bodies()),
    Change::States | Change::Rebuild | Change::Saved => {}
  });
}
