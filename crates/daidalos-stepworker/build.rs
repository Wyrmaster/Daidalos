//! With a custom OCCT location (`OCCT_DIR` or `OCCT_LIB_DIR`) the binary needs an rpath to find the libraries at run
//! time. The kernel crate's own link arguments do not reach this binary, so the logic of `daidalos-app/build.rs` is
//! repeated here.

fn main() {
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
