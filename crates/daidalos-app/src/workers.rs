//! Clean shutdown (T-52): the process must not end while a worker thread is still inside an OpenCascade call, because
//! the static destructors of the library then race with it. `blocking` runs work on a background thread like
//! `gio::spawn_blocking` and counts it; `retire` takes over a cancelled rebuild whose handle would otherwise be
//! dropped (a drop only sets the cancel flag, the thread runs on); `shutdown` joins the rebuilds of every session and
//! waits for the counted work before `run` returns.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::session::Session;
use daidalos_model::rebuild::RebuildHandle;

/// How long the end of the process waits for background work (a kernel call cannot be interrupted).
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(30);

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
  static RETIRED: RefCell<Vec<RebuildHandle>> = const { RefCell::new(Vec::new()) };
  static SESSIONS: RefCell<Vec<Weak<Session>>> = const { RefCell::new(Vec::new()) };
}

/// One piece of counted background work; it counts until it is dropped.
struct Counted;

impl Counted {
  fn start() -> Self {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    Self
  }
}

impl Drop for Counted {
  fn drop(&mut self) {
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
  }
}

/// Runs `work` on a background thread (like `gio::spawn_blocking`) and counts it until it has returned, even when the
/// caller stops waiting for the result.
pub async fn blocking<T: Send + 'static>(
  work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Box<dyn std::any::Any + Send + 'static>> {
  let counted = Counted::start();
  gtk::gio::spawn_blocking(move || {
    let _counted = counted;
    work()
  })
  .await
}

/// How many pieces of counted work are running.
pub fn in_flight() -> usize {
  IN_FLIGHT.load(Ordering::SeqCst)
}

/// Waits until no counted work runs; false when `limit` passed first.
pub fn wait_idle(limit: Duration) -> bool {
  let started = Instant::now();
  while in_flight() > 0 {
    if started.elapsed() > limit {
      return false;
    }
    std::thread::sleep(Duration::from_millis(10));
  }
  true
}

/// Cancels a rebuild nobody waits for any more and keeps its handle until `shutdown`, which joins it. Finished ones
/// are let go.
pub fn retire(handle: RebuildHandle) {
  handle.cancel();
  RETIRED.with_borrow_mut(|retired| {
    retired.retain(|old| !old.is_finished());
    retired.push(handle);
  });
}

/// Makes `session` known, so `shutdown` stops its rebuild.
pub fn register(session: &Rc<Session>) {
  SESSIONS.with_borrow_mut(|sessions| {
    sessions.retain(|known| known.strong_count() > 0);
    sessions.push(Rc::downgrade(session));
  });
}

/// Stops every rebuild and waits for the counted work. Call it on the main thread before the process ends. Returns
/// false when the work did not end within the limit.
pub fn shutdown() -> bool {
  let retired = RETIRED.with_borrow_mut(std::mem::take);
  for handle in retired {
    handle.cancel();
    handle.join();
  }
  let sessions = SESSIONS.with_borrow_mut(std::mem::take);
  for session in sessions.iter().filter_map(Weak::upgrade) {
    session.stop_workers();
  }
  let idle = wait_idle(SHUTDOWN_LIMIT);
  if !idle {
    eprintln!("daidalos: background work did not end in time");
  }
  idle
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The counter is global and tests run side by side, so this does not compare it with a reading taken earlier (another
  /// test may start or end work in between); it only looks at what must hold whoever else is counted.
  #[test]
  fn counted_work_is_waited_for_until_it_ends() {
    let counted = Counted::start();
    assert!(in_flight() >= 1, "work that runs is counted");
    assert!(
      !wait_idle_for(0, Duration::from_millis(30)),
      "work that runs is waited for, up to the limit"
    );
    drop(counted);
    assert!(
      wait_idle_for(0, Duration::from_secs(30)),
      "when all work has ended nothing is counted"
    );
  }

  /// `wait_idle` for tests that run next to others: waits until the counter is down to `base`.
  fn wait_idle_for(base: usize, limit: Duration) -> bool {
    let started = Instant::now();
    while in_flight() > base {
      if started.elapsed() > limit {
        return false;
      }
      std::thread::sleep(Duration::from_millis(5));
    }
    true
  }
}
