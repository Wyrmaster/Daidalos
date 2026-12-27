//! `EventGate`: events that arrive while a tool is already handling one (an observer reacting to the tool's own command
//! calls back into the tool UI) must not be lost when they matter. The gate runs an event at once when it is idle;
//! otherwise it queues the events the caller wants to keep (Escape and Enter, which cancel and confirm) and runs them
//! right after the current one. Events that were caused by the tool itself (selection changes) are dropped.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

pub struct EventGate<E> {
  busy: Cell<bool>,
  queue: RefCell<VecDeque<E>>,
}

impl<E> Default for EventGate<E> {
  fn default() -> Self {
    Self {
      busy: Cell::new(false),
      queue: RefCell::default(),
    }
  }
}

impl<E> EventGate<E> {
  /// Runs `handle` for the event, now or (when `keep`) right after the event that is running.
  pub fn submit(&self, event: E, keep: impl Fn(&E) -> bool, handle: &mut dyn FnMut(&E)) {
    if self.busy.replace(true) {
      if keep(&event) {
        self.queue.borrow_mut().push_back(event);
      }
      return;
    }
    handle(&event);
    loop {
      let next = self.queue.borrow_mut().pop_front();
      match next {
        Some(next) => handle(&next),
        None => break,
      }
    }
    self.busy.set(false);
  }

  #[cfg(test)]
  pub fn queued(&self) -> usize {
    self.queue.borrow().len()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn an_idle_gate_runs_the_event_at_once() {
    let gate = EventGate::default();
    let mut seen = Vec::new();
    gate.submit(1, |_| true, &mut |event| seen.push(*event));
    assert_eq!(seen, vec![1]);
  }

  #[test]
  fn a_reentrant_event_that_matters_runs_after_the_current_one_and_is_not_lost() {
    let gate = EventGate::default();
    let seen = RefCell::new(Vec::new());
    gate.submit("enter", |event| *event != "selection", &mut |event| {
      seen.borrow_mut().push(format!("start {event}"));
      if *event == "enter" {
        // What an observer does while the tool executes its command.
        gate.submit("selection", |e| *e != "selection", &mut |_| unreachable!("dropped"));
        gate.submit("escape", |e| *e != "selection", &mut |_| {
          unreachable!("queued, not run here")
        });
        assert_eq!(gate.queued(), 1);
      }
      seen.borrow_mut().push(format!("end {event}"));
    });
    assert_eq!(
      *seen.borrow(),
      vec!["start enter", "end enter", "start escape", "end escape"]
    );
    assert_eq!(gate.queued(), 0);
  }
}
