//! 2D sketch geometry, constraints, solver and profile finder.

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn crate_name_is_set() {
    assert_eq!(CRATE_NAME, "daidalos-sketch");
  }
}
