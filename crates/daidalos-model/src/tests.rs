use super::*;

mod document;
mod expr;
mod hostile;
mod parameters;
mod support;

#[test]
fn crate_name_is_set() {
  assert_eq!(CRATE_NAME, "daidalos-model");
}
