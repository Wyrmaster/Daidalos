//! Function pointers of the GL context GTK made. GTK loads GL through libepoxy, so the same library is opened here at
//! run time (it is already loaded in the process): no `libepoxy-devel` and no EGL/GLX specific code is needed.
//! libepoxy exports every function `glFoo` as the data symbol `epoxy_glFoo` that holds a function pointer.

use std::ffi::c_void;

/// An open libepoxy.
pub struct Epoxy {
  library: libloading::Library,
}

impl Epoxy {
  pub fn open() -> Result<Self, String> {
    // SAFETY: libepoxy has no initialisation code with side effects beyond its own state.
    let library = unsafe { libloading::Library::new("libepoxy.so.0") }
      .map_err(|error| format!("libepoxy.so.0 could not be loaded: {error}"))?;
    Ok(Self { library })
  }

  /// The address of a GL function, or null when libepoxy does not know it.
  pub fn address(&self, name: &str) -> *const c_void {
    let symbol = format!("epoxy_{name}\0");
    // SAFETY: the symbol is a pointer-sized variable (see the module comment); it is only read.
    unsafe {
      self
        .library
        .get::<*const *const c_void>(symbol.as_bytes())
        .map_or(std::ptr::null(), |variable| **variable)
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn libepoxy_resolves_core_functions_when_installed() {
    let Ok(epoxy) = Epoxy::open() else {
      eprintln!("skipped: libepoxy.so.0 is not installed");
      return;
    };
    assert!(!epoxy.address("glClear").is_null());
    assert!(epoxy.address("glNoSuchFunction").is_null());
  }
}
