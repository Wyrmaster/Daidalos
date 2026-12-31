//! Daidalos application entry point.

mod about;
mod app;
mod bench;
mod bench_report;
mod browser;
mod dialog_slot;
mod files;
mod forms;
mod header;
mod keymap;
mod manual;
mod measure;
mod panels;
mod parameters;
mod properties;
mod screenshots;
mod session;
mod settings;
mod settings_shortcuts;
mod settings_window;
mod shortcuts;
mod sketching;
mod smoke;
mod smoke_constraints;
mod smoke_edit;
mod smoke_features;
mod smoke_files;
mod smoke_flow;
mod smoke_flow_attack;
mod smoke_flow_attack_bar;
mod smoke_flow_attack_drag;
mod smoke_flow_attack_handles;
mod smoke_flow_attack_keys;
mod smoke_flow_attack_origin;
mod smoke_flow_attack_sketch_view;
mod smoke_flow_boxes;
mod smoke_flow_constraint_keys;
mod smoke_flow_edit;
mod smoke_flow_groups;
mod smoke_flow_handles;
mod smoke_flow_keys;
mod smoke_flow_measure;
mod smoke_flow_modify;
mod smoke_flow_origin;
mod smoke_flow_picks;
mod smoke_flow_settings;
mod smoke_flow_sketches;
mod smoke_flow_sweeps;
mod smoke_flow_tools;
mod smoke_flow_view;
mod smoke_flow_view_attack;
mod smoke_gl;
mod smoke_input;
mod smoke_launch;
mod smoke_manual;
mod smoke_modify;
mod smoke_panels;
mod smoke_pick;
mod smoke_sketch;
mod smoke_timeline;
mod smoke_tools;
mod smoke_transfer;
mod smoke_tutorial;
mod style;
#[cfg(test)]
mod test_support;
mod timeline;
mod toasts;
mod tools;
mod transfer;
mod viewport;
mod window;
mod workers;

use daidalos_io as _;

fn main() -> std::process::ExitCode {
  app::run()
}

#[cfg(test)]
mod tests {
  #[test]
  fn build_version_extends_version() {
    assert!(env!("DAIDALOS_BUILD").starts_with(env!("DAIDALOS_VERSION")));
  }
}
