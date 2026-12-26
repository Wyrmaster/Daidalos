//! The global kernel lock. OpenCascade must never be used from two threads at once, so every operation is a method on
//! [`Kernel`], which can only be obtained by holding the lock. The operations live in per-area modules
//! (`primitives`, `query`, `profile`, `features`, `transform`) as further `impl Kernel` blocks.

use std::sync::{Mutex, MutexGuard, PoisonError};

static KERNEL_LOCK: Mutex<()> = Mutex::new(());

/// Proof that the calling thread holds the kernel lock. The lock is released when this value is dropped.
///
/// Do not call [`Kernel::lock`] again while holding one; the lock is not reentrant.
pub struct Kernel {
  _guard: MutexGuard<'static, ()>,
}

impl Kernel {
  /// Blocks until the kernel is free and returns the guard. A panic in another thread does not poison the kernel.
  #[must_use = "the kernel lock is released as soon as the guard is dropped"]
  pub fn lock() -> Self {
    Self {
      _guard: KERNEL_LOCK.lock().unwrap_or_else(PoisonError::into_inner),
    }
  }
}
