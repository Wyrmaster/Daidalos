//! Builds the C++ shim and links the OpenCascade (OCCT) libraries.
//!
//! Overrides (all optional): `OCCT_DIR` (install prefix with `include/opencascade` and `lib`/`lib64`),
//! `OCCT_INCLUDE_DIR` (directory holding `Standard.hxx`) and `OCCT_LIB_DIR` (directory holding `libTK*.so`).
//! Without overrides the Fedora system paths are used.

use std::env;
use std::path::{Path, PathBuf};

const DEFAULT_INCLUDE_DIR: &str = "/usr/include/opencascade";
const DEFAULT_LIB_DIR: &str = "/usr/lib64";

/// The C++ files of the shim, in `src/`.
const CPP_SOURCES: &[&str] = &[
  "common.cpp",
  "primitives.cpp",
  "query.cpp",
  "profile.cpp",
  "features.cpp",
  "transform.cpp",
  "topology.cpp",
  "sweep.cpp",
  "dressup.cpp",
  "hole.cpp",
  "mesh.cpp",
  "step.cpp",
  "test_hook.cpp",
];

/// The OCCT toolkits the kernel needs.
const OCCT_LIBS: &[&str] = &[
  "TKernel",
  "TKMath",
  "TKG2d",
  "TKG3d",
  "TKGeomBase",
  "TKGeomAlgo",
  "TKBRep",
  "TKTopAlgo",
  "TKPrim",
  "TKBO",
  "TKBool",
  "TKFillet",
  "TKOffset",
  "TKMesh",
  "TKShHealing",
  "TKXSBase",
  "TKDE",
  "TKDESTEP",
];

fn env_path(name: &str) -> Option<PathBuf> {
  println!("cargo:rerun-if-env-changed={name}");
  env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
  candidates.iter().find(|path| path.is_dir()).cloned()
}

fn find_include_dir(prefix: Option<&Path>) -> PathBuf {
  if let Some(dir) = env_path("OCCT_INCLUDE_DIR") {
    return dir;
  }
  match prefix {
    Some(prefix) => first_existing(&[prefix.join("include/opencascade"), prefix.join("include")])
      .unwrap_or_else(|| prefix.join("include/opencascade")),
    None => PathBuf::from(DEFAULT_INCLUDE_DIR),
  }
}

fn find_lib_dir(prefix: Option<&Path>) -> PathBuf {
  if let Some(dir) = env_path("OCCT_LIB_DIR") {
    return dir;
  }
  match prefix {
    Some(prefix) => first_existing(&[prefix.join("lib64"), prefix.join("lib")]).unwrap_or_else(|| prefix.join("lib")),
    None => PathBuf::from(DEFAULT_LIB_DIR),
  }
}

fn fail(message: &str) -> ! {
  panic!("{message}");
}

fn check_occt(include_dir: &Path, lib_dir: &Path) {
  if !include_dir.join("Standard.hxx").is_file() {
    fail(&format!(
      "OpenCascade headers not found in {}. Install the development package (Fedora: `sudo dnf install \
       opencascade-devel`) or set OCCT_DIR, or OCCT_INCLUDE_DIR and OCCT_LIB_DIR.",
      include_dir.display()
    ));
  }
  for lib in OCCT_LIBS {
    if !lib_dir.join(format!("lib{lib}.so")).is_file() {
      fail(&format!(
        "OpenCascade library lib{lib}.so not found in {}. Set OCCT_DIR or OCCT_LIB_DIR to a complete OCCT installation.",
        lib_dir.display()
      ));
    }
  }
}

/// Reads `#define <name> <number>` from `Standard_Version.hxx`.
fn version_number(header: &str, name: &str) -> Option<u32> {
  header
    .lines()
    .filter_map(|line| line.trim().strip_prefix("#define")?.trim().strip_prefix(name))
    .find_map(|rest| rest.trim().parse().ok())
}

/// `Shape` is `Sync` because dropping a handle is the only unlocked operation and OCCT's reference count is atomic
/// from 7.9 on; refuse older headers.
fn check_version(include_dir: &Path) {
  let header = std::fs::read_to_string(include_dir.join("Standard_Version.hxx")).unwrap_or_default();
  let version = (
    version_number(&header, "OCC_VERSION_MAJOR"),
    version_number(&header, "OCC_VERSION_MINOR"),
  );
  if !matches!(version, (Some(major), Some(minor)) if (major, minor) >= (7, 9)) {
    fail("OpenCascade 7.9 or newer is required (the thread-safety of `Shape` relies on its atomic reference count).");
  }
}

fn main() {
  let prefix = env_path("OCCT_DIR");
  let include_dir = find_include_dir(prefix.as_deref());
  let lib_dir = find_lib_dir(prefix.as_deref());
  check_occt(&include_dir, &lib_dir);
  check_version(&include_dir);

  cxx_build::bridge("src/bridge.rs")
    .files(CPP_SOURCES.iter().map(|name| format!("src/{name}")))
    .std("c++17")
    // Handles convert to base-class handles with converting constructors instead of cast operators; GCC 13 (Ubuntu
    // 24.04) rejects `return derived_handle;` for a base-class handle with the cast operators of the default.
    .define("OCCT_HANDLE_NOCAST", None)
    .flag("-isystem")
    .flag(include_dir.to_str().expect("OCCT include path is not valid UTF-8"))
    .flag_if_supported("-Wall")
    .flag_if_supported("-Wextra")
    .warnings_into_errors(true)
    .compile("daidalos_kernel_bridge");

  println!("cargo:rustc-link-search=native={}", lib_dir.display());
  if lib_dir != Path::new(DEFAULT_LIB_DIR) {
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
  }
  for lib in OCCT_LIBS {
    println!("cargo:rustc-link-lib=dylib={lib}");
  }
  println!("cargo:rerun-if-changed=src/bridge.rs");
  for name in CPP_SOURCES {
    println!("cargo:rerun-if-changed=src/{name}");
  }
  println!("cargo:rerun-if-changed=src/bridge.h");
  println!("cargo:rerun-if-changed=src/internal.h");
}
