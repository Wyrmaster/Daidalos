use super::*;

mod analysis;
mod cases;
mod corner;
mod data;
mod degenerate;
mod drag;
mod entities;
mod geometry;
mod limits;
mod mirror;
mod offset;
mod profiles;
mod projected;
mod residuals;
mod snap;
mod solver;
mod support;
mod trim;

#[test]
fn crate_name_is_set() {
  assert_eq!(CRATE_NAME, "daidalos-sketch");
}
