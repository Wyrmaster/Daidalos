//! Geometry kernel: safe Rust wrapper around OpenCascade.
//!
//! ```no_run
//! let kernel = daidalos_kernel::Kernel::lock();
//! let shape = kernel.make_box(1.0, 2.0, 3.0).unwrap();
//! assert!((kernel.volume(&shape).unwrap() - 6.0).abs() < 1e-9);
//! ```

mod bridge;
mod datum;
mod dressup;
mod error;
mod features;
mod hole;
mod lock;
mod mesh;
mod primitives;
mod profile;
mod query;
mod sandbox;
mod shape;
mod step;
mod sweep;
mod topology;
mod transform;

pub use datum::Axis;
pub use dressup::DraftParams;
pub use error::{KernelError, KernelResult};
pub use features::{BodyOperation, BooleanOp, Extent, ExtrudeParams, RevolveParams, THROUGH_ALL_DISTANCE};
pub use hole::{HoleDepth, HoleKind, HoleParams};
pub use lock::Kernel;
pub use mesh::{
  COARSE_ANGLE, COARSE_DEVIATION, FINE_ANGLE, FINE_DEVIATION, Mesh, MeshQuality, NORMAL_ANGLE, NORMAL_DEVIATION,
};
pub use primitives::{MAX_SIZE, MIN_SIZE};
pub use profile::{MAX_SPLINE_POINTS, MAX_WIRE_CURVES, Plane, ProfileCurve};
pub use query::Distance;
#[cfg(feature = "test-support")]
pub use sandbox::ensure_test_worker;
pub use sandbox::{
  StepReply, WORKER_ENV, WORKER_PROGRAM, WorkerConfig, sandboxed_step_reply, sandboxed_step_reply_cancellable,
  worker_candidates,
};
pub use shape::{BoundingBox, Shape};
pub use step::MAX_STEP_FILE_BYTES;
pub use sweep::{LoftMode, SweepFrame};
pub use topology::{EdgeInfo, FaceInfo, SurfaceKind};
pub use transform::{CircularPattern, MAX_PATTERN_COUNT, RectangularPattern, Rotation};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests;
