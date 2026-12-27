//! Function pointers of the GL context GTK made. GTK loads GL through libepoxy, so the same library is opened here at
//! run time (it is already loaded in the process): no `libepoxy-devel` and no EGL/GLX specific code is needed.
//! libepoxy exports every function `glFoo` as the data symbol `epoxy_glFoo` that holds a function pointer.
//!
//! That pointer is a lazy stub until somebody called the function once: the stub resolves the real function on every
//! call (a symbol lookup) and rewrites libepoxy's own variable, not the copy that was read here. GTK itself only calls
//! a handful of functions, so most of the ones the renderer uses would stay on the slow path for good. Such a pointer
//! is therefore replaced by the real one, taken from `libGLESv2` (where libepoxy finds the core ES functions) or else
//! asked from `eglGetProcAddress` (the context is current while the renderer is made; libepoxy's way for extensions).
//! This is done for OpenGL ES contexts only (`GL_VERSION` starts with "OpenGL ES"), which is what the viewport asks
//! for; on anything else libepoxy's pointers are kept and a line says so once. The renderer is made again for every
//! GL context (realize), so a lost context loads its functions again.

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int, c_void};

/// An open libepoxy and the places the real functions can be asked for.
pub struct Epoxy {
  library: libloading::Library,
  egl: Option<libloading::Library>,
  gles: Option<libloading::Library>,
  stats: Cell<LoadStats>,
  /// Stubs are replaced (the current context is OpenGL ES).
  replace: bool,
}

/// How the function pointers were found (for the benchmark report).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoadStats {
  /// Functions asked for that libepoxy knows.
  pub functions: usize,
  /// Of those, pointers that still were libepoxy's lazy stubs.
  pub stubs: usize,
  /// Stubs replaced by the real function.
  pub resolved: usize,
}

#[repr(C)]
struct DlInfo {
  file: *const c_char,
  base: *mut c_void,
  symbol: *const c_char,
  address: *mut c_void,
}

unsafe extern "C" {
  fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
}

type GetProcAddress = unsafe extern "C" fn(*const c_char) -> *const c_void;

/// Whether the address lies inside libepoxy (so it is one of its lazy stubs, not a driver function).
fn is_epoxy_stub(address: *const c_void) -> bool {
  let mut info = DlInfo {
    file: std::ptr::null(),
    base: std::ptr::null_mut(),
    symbol: std::ptr::null(),
    address: std::ptr::null_mut(),
  };
  // SAFETY: `dladdr` only reads the address and fills the struct; the file name it returns is valid while the library is
  // loaded.
  let found = unsafe { dladdr(address, &mut info) } != 0 && !info.file.is_null();
  // SAFETY: the pointer is a NUL terminated string of the dynamic loader.
  found && is_epoxy_file(&unsafe { CStr::from_ptr(info.file) }.to_string_lossy())
}

/// Whether a path from `dladdr` is libepoxy itself (by the file name, not by any folder in the path).
fn is_epoxy_file(path: &str) -> bool {
  path
    .rsplit('/')
    .next()
    .is_some_and(|name| name.starts_with("libepoxy.so"))
}

fn open_optional(name: &str) -> Option<libloading::Library> {
  // SAFETY: the GL libraries have no initialisation code with side effects beyond their own state.
  unsafe { libloading::Library::new(name) }.ok()
}

impl Epoxy {
  pub fn open() -> Result<Self, String> {
    // SAFETY: libepoxy has no initialisation code with side effects beyond its own state.
    let library = unsafe { libloading::Library::new("libepoxy.so.0") }
      .map_err(|error| format!("libepoxy.so.0 could not be loaded: {error}"))?;
    let mut epoxy = Self {
      library,
      egl: open_optional("libEGL.so.1"),
      gles: open_optional("libGLESv2.so.2"),
      stats: Cell::default(),
      replace: false,
    };
    epoxy.replace = epoxy.is_gles_context();
    if !epoxy.replace {
      eprintln!("daidalos: the GL context is not OpenGL ES; the libepoxy function pointers are used as they are");
    }
    Ok(epoxy)
  }

  /// `GL_VERSION` of the current context starts with "OpenGL ES".
  fn is_gles_context(&self) -> bool {
    type GetString = unsafe extern "C" fn(u32) -> *const c_char;
    const GL_VERSION: u32 = 0x1F02;
    let pointer = self.epoxy_pointer("glGetString");
    if pointer.is_null() {
      return false;
    }
    // SAFETY: `glGetString` has this signature; calling libepoxy's pointer (a stub or the function) is what GTK does, and
    // the context is current while the renderer is made. The string is NUL terminated and valid until the next call.
    unsafe {
      let version = std::mem::transmute::<*const c_void, GetString>(pointer)(GL_VERSION);
      !version.is_null() && CStr::from_ptr(version).to_string_lossy().starts_with("OpenGL ES")
    }
  }

  /// The pointer in libepoxy's variable for `name`, null when it does not know the function.
  fn epoxy_pointer(&self, name: &str) -> *const c_void {
    let symbol = format!("epoxy_{name}\0");
    // SAFETY: the symbol is a pointer-sized variable (see the module comment); it is only read.
    unsafe {
      self
        .library
        .get::<*const *const c_void>(symbol.as_bytes())
        .map_or(std::ptr::null(), |variable| **variable)
    }
  }

  /// The real function for `name`: from libGLESv2 first (as libepoxy does for core functions), else from the EGL of the
  /// current context; null when neither knows it.
  fn real_pointer(&self, name: &str) -> *const c_void {
    let symbol = format!("{name}\0");
    let from_gles = self.gles.as_ref().map_or(std::ptr::null(), |gles| {
      // SAFETY: the symbol is a function; only its address is taken.
      unsafe {
        gles
          .get::<*const c_void>(symbol.as_bytes())
          .map_or(std::ptr::null(), |function| *function)
      }
    });
    if !from_gles.is_null() {
      return from_gles;
    }
    self.egl.as_ref().map_or(std::ptr::null(), |egl| {
      // SAFETY: `eglGetProcAddress` takes a NUL terminated name and returns a function pointer or null.
      unsafe {
        egl
          .get::<GetProcAddress>(b"eglGetProcAddress\0")
          .map_or(std::ptr::null(), |lookup| lookup(symbol.as_ptr().cast()))
      }
    })
  }

  /// The address of a GL function, or null when libepoxy does not know it. A lazy stub is replaced by the real function.
  pub fn address(&self, name: &str) -> *const c_void {
    let pointer = self.epoxy_pointer(name);
    if pointer.is_null() {
      return pointer;
    }
    let mut stats = self.stats.get();
    stats.functions += 1;
    let mut found = pointer;
    if self.replace && is_epoxy_stub(pointer) {
      stats.stubs += 1;
      let real = self.real_pointer(name);
      if !real.is_null() {
        stats.resolved += 1;
        found = real;
      }
    }
    self.stats.set(stats);
    found
  }

  pub fn stats(&self) -> LoadStats {
    self.stats.get()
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

  #[test]
  fn a_libc_function_is_not_an_epoxy_stub() {
    let address = libc_function as *const c_void;
    assert!(!is_epoxy_stub(address));
    assert!(!is_epoxy_stub(std::ptr::null()));
  }

  unsafe extern "C" {
    #[link_name = "strlen"]
    fn libc_function(text: *const i8) -> usize;
  }

  #[test]
  fn only_the_library_file_name_counts() {
    assert!(is_epoxy_file("/usr/lib64/libepoxy.so.0"));
    assert!(is_epoxy_file("libepoxy.so.0.0.0"));
    assert!(!is_epoxy_file("/home/libepoxy/libGLESv2.so.2"));
    assert!(!is_epoxy_file("/usr/lib64/libc.so.6"));
  }

  #[test]
  fn counting_without_a_context_never_resolves_more_than_it_found() {
    let Ok(epoxy) = Epoxy::open() else {
      return;
    };
    for name in ["glClear", "glDrawArrays", "glNoSuchFunction"] {
      epoxy.address(name);
    }
    let stats = epoxy.stats();
    assert!(stats.resolved <= stats.stubs && stats.stubs <= stats.functions);
  }
}
