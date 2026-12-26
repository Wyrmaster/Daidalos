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

/// With a custom OCCT location (`OCCT_DIR` or `OCCT_LIB_DIR`) the binary needs an rpath to find the libraries at run
/// time. The kernel crate's own link arguments do not reach this binary, so the same minimal logic is repeated here.
fn emit_occt_rpath() {
  println!("cargo:rerun-if-env-changed=OCCT_DIR");
  println!("cargo:rerun-if-env-changed=OCCT_LIB_DIR");
  let lib_dir = std::env::var_os("OCCT_LIB_DIR")
    .map(std::path::PathBuf::from)
    .or_else(|| {
      let prefix = std::path::PathBuf::from(std::env::var_os("OCCT_DIR")?);
      Some(if prefix.join("lib64").is_dir() {
        prefix.join("lib64")
      } else {
        prefix.join("lib")
      })
    });
  if let Some(dir) = lib_dir.filter(|dir| dir != std::path::Path::new("/usr/lib64")) {
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
  }
}

fn main() {
  emit_occt_rpath();
  let build_number = std::env::var("DAIDALOS_BUILD_NUMBER").ok();
  let (version, build) = version::resolve(describe().as_deref(), build_number.as_deref());
  println!("cargo:rustc-env=DAIDALOS_VERSION={version}");
  println!("cargo:rustc-env=DAIDALOS_BUILD={build}");
  println!("cargo:rerun-if-env-changed=DAIDALOS_BUILD_NUMBER");
  println!("cargo:rerun-if-changed=../../.git/HEAD");
  println!("cargo:rerun-if-changed=../../.git/refs/tags");
  println!("cargo:rerun-if-changed=../../.git/packed-refs");
}
