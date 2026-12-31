use super::*;

mod bench;
mod bracket;
mod document;
mod expr;
mod groups;
mod groups_attack;
mod history;
mod hostile;
mod import;
mod mesh;
mod model_support;
mod naming;
mod parameters;
mod projection;
mod rebuild;
mod rebuild_kinds;
mod rebuild_support;
mod repeated_bodies;
mod scale;
mod scale_attack;
mod scale_axes_attack;
mod step_bodies;
mod support;
mod timeline;

#[test]
fn crate_name_is_set() {
  assert_eq!(CRATE_NAME, "daidalos-model");
}
