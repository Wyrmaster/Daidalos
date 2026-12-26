//! Exports `DAIDALOS_VERSION` and `DAIDALOS_BUILD` derived from the git tag.

#[path = "build/version.rs"]
mod version;

use std::process::Command;

fn describe() -> Option<String> {
  let output = Command::new("git")
    .args(["describe", "--tags", "--match", "v*"])
    .output()
    .ok()?;
  output
    .status
    .success()
    .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn main() {
  let build_number = std::env::var("DAIDALOS_BUILD_NUMBER").ok();
  let (version, build) = version::resolve(describe().as_deref(), build_number.as_deref());
  println!("cargo:rustc-env=DAIDALOS_VERSION={version}");
  println!("cargo:rustc-env=DAIDALOS_BUILD={build}");
  println!("cargo:rerun-if-env-changed=DAIDALOS_BUILD_NUMBER");
  println!("cargo:rerun-if-changed=../../.git/HEAD");
  println!("cargo:rerun-if-changed=../../.git/refs/tags");
  println!("cargo:rerun-if-changed=../../.git/packed-refs");
}
