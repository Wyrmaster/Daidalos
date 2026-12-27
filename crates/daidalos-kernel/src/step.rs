//! STEP import and export (millimetres).
//!
//! Reading untrusted bytes goes through the worker process ([`Kernel::read_step_sandboxed`]); the in-process readers
//! carry `unsandboxed` in their name and are for files the application wrote itself and for the worker.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::bridge::ffi;
use crate::error::{KernelError, KernelResult};
use crate::lock::Kernel;
use crate::sandbox::{StepReply, WorkerConfig, sandboxed_step_reply};
use crate::shape::Shape;

/// Largest STEP file (or byte buffer) the reader accepts, in bytes.
pub const MAX_STEP_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// A worker reply starts exactly like this (our own writer's output, no leading white space or byte order mark).
const REPLY_HEADER: &[u8] = b"ISO-10303-21;";
/// Every STEP file starts with this marker (after optional white space).
const STEP_MARKER: &[u8] = b"ISO-10303-21";
/// How many bytes at the start of a file are searched for the marker.
const HEADER_BYTES: usize = 256;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A file in the temp directory that is removed when dropped.
struct TempFile {
  path: PathBuf,
}

impl TempFile {
  /// Creates a new, empty file with an unpredictable name; fails when the name is taken.
  fn create() -> KernelResult<Self> {
    let nanos = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map_or(0, |elapsed| elapsed.as_nanos());
    let name = format!(
      "daidalos-step-{}-{}-{nanos}.stp",
      std::process::id(),
      TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(name);
    File::options()
      .write(true)
      .create_new(true)
      .open(&path)
      .map_err(|error| KernelError::new(format!("cannot create a temporary file: {error}")))?;
    Ok(Self { path })
  }
}

impl Drop for TempFile {
  fn drop(&mut self) {
    // Nothing to do when the file is already gone.
    let _ = fs::remove_file(&self.path);
  }
}

fn path_text(path: &Path) -> KernelResult<&str> {
  let text = path
    .to_str()
    .ok_or_else(|| KernelError::new("the file path is not valid UTF-8"))?;
  if text.contains('\0') {
    return Err(KernelError::new("the file path must not contain a NUL character"));
  }
  Ok(text)
}

fn check_header(start: &[u8]) -> KernelResult<()> {
  let text = start.trim_ascii_start();
  let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text).trim_ascii_start();
  if text.starts_with(STEP_MARKER) {
    Ok(())
  } else {
    Err(KernelError::new(
      "the file is not a STEP file (the ISO-10303-21 header is missing)",
    ))
  }
}

/// The checks that need no OpenCascade: size and header of a STEP file in memory.
pub(crate) fn check_input(bytes: &[u8]) -> KernelResult<()> {
  check_size(bytes.len() as u64)?;
  check_header(&bytes[..bytes.len().min(HEADER_BYTES)])
}

fn check_size(size: u64) -> KernelResult<()> {
  if size == 0 {
    return Err(KernelError::new("the STEP file is empty"));
  }
  if size > MAX_STEP_FILE_BYTES {
    return Err(KernelError::new(format!(
      "the STEP file is larger than the limit of {} MB",
      MAX_STEP_FILE_BYTES / (1024 * 1024)
    )));
  }
  Ok(())
}

fn check_file(path: &Path) -> KernelResult<()> {
  let io_error = |error: std::io::Error| KernelError::new(format!("cannot read {}: {error}", path.display()));
  let file = File::open(path).map_err(io_error)?;
  let metadata = file.metadata().map_err(io_error)?;
  if !metadata.is_file() {
    return Err(KernelError::new(format!("{} is not a file", path.display())));
  }
  check_size(metadata.len())?;
  let mut start = Vec::new();
  file
    .take(HEADER_BYTES as u64)
    .read_to_end(&mut start)
    .map_err(io_error)?;
  check_header(&start)
}

fn solids_from(list: &ffi::OcctShapeList) -> KernelResult<Vec<Shape>> {
  (0..ffi::shape_list_size(list))
    .map(|index| Ok(Shape::from_ffi(ffi::shape_list_get(list, index)?)))
    .collect()
}

impl Kernel {
  /// Reads the solids of a STEP file held in memory in a worker process, so that a damaged or hostile file cannot
  /// crash the application: a crash, a timeout, too much memory or output all come back as an error. Units are
  /// converted to mm and every solid is checked. Use this for every file that is not the application's own output.
  ///
  /// The worker runs without the kernel lock; this call only needs `self` for converting its reply
  /// ([`Kernel::shapes_from_reply`]). To keep the lock free during the (possibly long) read, call
  /// [`sandboxed_step_reply`] first and take the lock afterwards.
  pub fn read_step_sandboxed(&self, bytes: &[u8], config: &WorkerConfig) -> KernelResult<Vec<Shape>> {
    self.shapes_from_reply(&sandboxed_step_reply(bytes, config)?)
  }

  /// Turns the reply of the worker into shapes (one per solid). The reply is the worker's own clean STEP output,
  /// but it is still checked like any input: size, header and `BRepCheck` of every solid.
  pub fn shapes_from_reply(&self, reply: &StepReply) -> KernelResult<Vec<Shape>> {
    let bytes = reply.as_bytes();
    if !bytes.starts_with(REPLY_HEADER) {
      return Err(KernelError::new(
        "the STEP worker sent a reply that is not a STEP file; file refused",
      ));
    }
    self.read_bytes_in_process(bytes)
  }

  fn read_file_in_process(&self, path: &Path) -> KernelResult<Vec<Shape>> {
    check_file(path)?;
    let list = ffi::read_step_file(path_text(path)?)?;
    solids_from(&list)
  }

  fn read_bytes_in_process(&self, bytes: &[u8]) -> KernelResult<Vec<Shape>> {
    check_input(bytes)?;
    let temp = TempFile::create()?;
    fs::write(&temp.path, bytes)
      .map_err(|error| KernelError::new(format!("cannot write a temporary file: {error}")))?;
    self.read_file_in_process(&temp.path)
  }

  /// Reads the solids of a STEP file in this process (units are converted to mm), each as its own shape. Rejects
  /// empty and huge files ([`MAX_STEP_FILE_BYTES`]), files without the STEP header, files without solids and solids
  /// that fail the validity check (`BRepCheck_Analyzer`).
  ///
  /// UNSANDBOXED: a damaged file can crash OpenCascade and with it the process. Only for files the application wrote
  /// itself, for tests and for the worker; use [`Kernel::read_step_sandboxed`] for anything else. Needs the cargo
  /// feature `unsandboxed-step`.
  #[cfg(any(test, feature = "unsandboxed-step"))]
  pub fn read_step_unsandboxed(&self, path: &Path) -> KernelResult<Vec<Shape>> {
    self.read_file_in_process(path)
  }

  /// Like [`Kernel::read_step_unsandboxed`] for a STEP file held in memory (it goes through a temporary file).
  /// UNSANDBOXED, see there.
  #[cfg(any(test, feature = "unsandboxed-step"))]
  pub fn read_step_bytes_unsandboxed(&self, bytes: &[u8]) -> KernelResult<Vec<Shape>> {
    self.read_bytes_in_process(bytes)
  }

  /// Writes shapes to a STEP file in mm. At least one and at most 10000 shapes.
  pub fn write_step(&self, shapes: &[&Shape], path: &Path) -> KernelResult<()> {
    let mut list = ffi::new_shape_list()?;
    for shape in shapes {
      ffi::shape_list_add(list.pin_mut(), shape.as_ffi())?;
    }
    ffi::write_step_file(path_text(path)?, &list)?;
    Ok(())
  }

  /// Like [`Kernel::write_step`], returning the file contents (it goes through a temporary file).
  pub fn write_step_bytes(&self, shapes: &[&Shape]) -> KernelResult<Vec<u8>> {
    let temp = TempFile::create()?;
    self.write_step(shapes, &temp.path)?;
    let mut bytes = Vec::new();
    File::open(&temp.path)
      .and_then(|mut file| file.read_to_end(&mut bytes))
      .map_err(|error| KernelError::new(format!("cannot read the temporary file: {error}")))?;
    Ok(bytes)
  }
}
