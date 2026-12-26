//! Geometry kernel: safe Rust wrapper around OpenCascade.
//!
//! ```no_run
//! let kernel = daidalos_kernel::Kernel::lock();
//! let shape = kernel.make_box(1.0, 2.0, 3.0).unwrap();
//! assert!((kernel.volume(&shape).unwrap() - 6.0).abs() < 1e-9);
//! ```

mod bridge;
mod error;
mod lock;
mod primitives;
mod query;
mod shape;

pub use error::{KernelError, KernelResult};
pub use lock::Kernel;
pub use primitives::{MAX_SIZE, MIN_SIZE};
pub use shape::{BoundingBox, Shape};

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests;
