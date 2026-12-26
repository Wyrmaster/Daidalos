//! Geometry kernel: safe Rust wrapper around OpenCascade.
//!
//! ```no_run
//! let kernel = daidalos_kernel::Kernel::lock();
//! let shape = kernel.make_box(1.0, 2.0, 3.0).unwrap();
//! assert!((kernel.volume(&shape).unwrap() - 6.0).abs() < 1e-9);
//! ```

mod bridge;
mod error;
mod features;
mod lock;
mod primitives;
mod profile;
mod query;
mod shape;
mod transform;

pub use error::{KernelError, KernelResult};
pub use features::{BodyOperation, BooleanOp, Extent, ExtrudeParams, RevolveParams, THROUGH_ALL_DISTANCE};
pub use lock::Kernel;
pub use primitives::{MAX_SIZE, MIN_SIZE};
pub use profile::{MAX_SPLINE_POINTS, MAX_WIRE_CURVES, Plane, ProfileCurve};
pub use shape::{BoundingBox, Shape};
pub use transform::{CircularPattern, MAX_PATTERN_COUNT, RectangularPattern, Rotation};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests;
