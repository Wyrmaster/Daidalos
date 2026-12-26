use super::*;

mod document;
mod expr;
mod hostile;
mod naming;
mod parameters;
mod rebuild;
mod rebuild_kinds;
mod rebuild_support;
mod support;

#[test]
fn crate_name_is_set() {
  assert_eq!(CRATE_NAME, "daidalos-model");
}
