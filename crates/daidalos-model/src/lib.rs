//! Document, timeline, parameters, expressions, rebuild and undo.

use daidalos_kernel as _;
use daidalos_sketch as _;

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn crate_name_is_set() {
    assert_eq!(CRATE_NAME, "daidalos-model");
  }
}
