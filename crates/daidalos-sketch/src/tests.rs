use super::*;

mod cases;
mod degenerate;
mod drag;
mod entities;
mod limits;
mod residuals;
mod solver;
mod support;

#[test]
fn crate_name_is_set() {
  assert_eq!(CRATE_NAME, "daidalos-sketch");
}
