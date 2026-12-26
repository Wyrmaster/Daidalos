//! Daidalos application entry point.

use daidalos_io as _;

#[cfg(test)]
#[path = "../build/version.rs"]
#[allow(dead_code)]
mod version;

/// Application name and version line, e.g. `Daidalos 1.2.3`.
fn banner() -> String {
  format!("Daidalos {}", env!("DAIDALOS_VERSION"))
}

fn main() {
  println!("{}", banner());
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn banner_names_the_app() {
    assert!(banner().starts_with("Daidalos "));
  }

  #[test]
  fn build_version_extends_version() {
    assert!(env!("DAIDALOS_BUILD").starts_with(env!("DAIDALOS_VERSION")));
  }
}
