//! Safe wrapper types around OpenCascade shapes.

use cxx::UniquePtr;

use crate::bridge::ffi;

/// A handle to an OpenCascade shape (`TopoDS_Shape`). Shapes are immutable values: operations return new shapes.
///
/// Creating, querying and combining shapes needs the [`Kernel`](crate::Kernel) lock. Moving a `Shape` between threads
/// and dropping it does not: the handle is reference counted atomically and a shape is never modified after creation.
pub struct Shape {
  inner: UniquePtr<ffi::OcctShape>,
}

// SAFETY: `Shape` owns a `TopoDS_Shape`, which holds a `TopoDS_TShape` through `Handle(...)`. OCCT operations may
// mutate the `TShape`s of their input (caches, triangulations, tolerances), so a shape is only safe to move to another
// thread because every operation that reads or builds shapes needs the `Kernel` lock and therefore never overlaps
// with another one. The only unlocked operations are copying and dropping handles; the reference count of
// `Standard_Transient` (`myRefCount_`) is a `std::atomic<int>` from OCCT 7.9 on (`build.rs` refuses older headers).
unsafe impl Send for Shape {}

// SAFETY: a shared `&Shape` can only be used through `Kernel` methods, and a `Kernel` exists only while its holder owns
// the global lock, so two threads never touch the same shape at the same time. The sole unlocked operation is dropping
// or cloning the handle (the atomic reference count above); the last drop frees the `TShape` on whichever thread gets
// there. This lets a `Shape` sit in an `Arc` that is published to other threads (the model snapshot of the rebuild).
unsafe impl Sync for Shape {}

impl std::fmt::Debug for Shape {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str("Shape")
  }
}

impl Shape {
  pub(crate) fn from_ffi(inner: UniquePtr<ffi::OcctShape>) -> Self {
    Self { inner }
  }

  pub(crate) fn as_ffi(&self) -> &ffi::OcctShape {
    self.inner.as_ref().expect("a Shape always holds a shape")
  }
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
  pub min: [f64; 3],
  pub max: [f64; 3],
}

impl BoundingBox {
  /// Size along X, Y and Z.
  pub fn size(&self) -> [f64; 3] {
    [
      self.max[0] - self.min[0],
      self.max[1] - self.min[1],
      self.max[2] - self.min[2],
    ]
  }
}

impl From<ffi::Bounds> for BoundingBox {
  fn from(bounds: ffi::Bounds) -> Self {
    Self {
      min: [bounds.min_x, bounds.min_y, bounds.min_z],
      max: [bounds.max_x, bounds.max_y, bounds.max_z],
    }
  }
}
