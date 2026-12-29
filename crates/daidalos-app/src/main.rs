//! Daidalos application entry point.

mod about;
mod app;
mod bench;
mod bench_report;
mod browser;
mod forms;
mod header;
mod measure;
mod panels;
mod parameters;
mod properties;
mod session;
mod settings;
mod shortcuts;
mod sketching;
mod smoke;
mod smoke_constraints;
mod smoke_edit;
mod smoke_features;
mod smoke_gl;
mod smoke_modify;
mod smoke_panels;
mod smoke_pick;
mod smoke_sketch;
mod smoke_timeline;
mod smoke_tools;
mod style;
mod timeline;
mod toasts;
mod tools;
mod viewport;
mod window;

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
