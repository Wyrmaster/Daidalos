use super::*;

mod document;
mod expr;
mod history;
mod hostile;
mod naming;
mod parameters;
mod rebuild;
mod rebuild_kinds;
mod rebuild_support;
mod support;
mod timeline;

#[test]
fn crate_name_is_set() {
  assert_eq!(CRATE_NAME, "daidalos-model");
}
