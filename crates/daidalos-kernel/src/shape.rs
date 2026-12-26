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

// SAFETY: `Shape` owns a `TopoDS_Shape`, which holds a `TopoDS_TShape` through `Handle(...)`. The reference count of
// `Standard_Transient` (`myRefCount_`) is atomic in OCCT 7.9.3 (`std::atomic<int>`), so copying and dropping handles on
// different threads is sound. The invariant we add: a shape is never modified after it is created (operations build new
// shapes), so no thread ever mutates data another thread reads. Everything that reads geometry or builds shapes needs
// the `Kernel` lock. This relies on OCCT >= 7.9 keeping the refcount atomic and on never exposing mutating calls.
unsafe impl Send for Shape {}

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
