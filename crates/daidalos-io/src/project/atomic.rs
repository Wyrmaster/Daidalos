//! Writing a file so that it is either the old one or the complete new one.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::error::ProjectError;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Removes the temporary file unless it was renamed.
struct Temp {
  path: PathBuf,
  keep: bool,
}

impl Drop for Temp {
  fn drop(&mut self) {
    if !self.keep {
      // The file may be gone already; there is nobody to tell.
      let _ = fs::remove_file(&self.path);
    }
  }
}

/// The longest part of the target's name that goes into the temporary name (file names are limited to 255 bytes).
const MAX_STEM_BYTES: usize = 100;
const DEFAULT_MODE: u32 = 0o644;

/// `.<name cut to 100 bytes>.<pid>.<n>.tmp` next to the target. Works on raw bytes, so names that are not UTF-8 are fine.
/// A crash between creating and renaming leaves such a file behind; it is never read and may be deleted.
fn temp_path(target: &Path) -> Result<PathBuf, ProjectError> {
  let name = target
    .file_name()
    .ok_or_else(|| ProjectError::Invalid(format!("'{}' is not a file name", target.display())))?;
  let bytes = name.as_bytes();
  let stem = &bytes[..bytes.len().min(MAX_STEM_BYTES)];
  let mut unique = OsString::from(".");
  unique.push(OsStr::from_bytes(stem));
  unique.push(format!(
    ".{}.{}.tmp",
    std::process::id(),
    COUNTER.fetch_add(1, Ordering::Relaxed)
  ));
  Ok(target.with_file_name(unique))
}

/// Calls `write` with a new temporary file next to `target`, syncs it and renames it over `target`. When anything
/// fails the temporary file is removed and `target` is untouched. The new file keeps the permissions of an existing
/// target, else it gets 0644 minus the umask. (A symbolic link at `target` is replaced by the file, not followed.)
pub fn write_atomically<F>(target: &Path, write: F) -> Result<(), ProjectError>
where
  F: FnOnce(&mut File) -> Result<(), ProjectError>,
{
  let path = temp_path(target)?;
  let mut file = create_like(&path, target)?;
  let mut temp = Temp { path, keep: false };
  write(&mut file)?;
  file
    .sync_all()
    .map_err(|error| ProjectError::io(format!("cannot flush {}", temp.path.display()), error))?;
  drop(file);
  fs::rename(&temp.path, target)
    .map_err(|error| ProjectError::io(format!("cannot replace {}", target.display()), error))?;
  temp.keep = true;
  sync_directory(target);
  Ok(())
}

/// Creates the temporary file with the mode of the existing target, or 0644 minus the umask.
fn create_like(path: &Path, target: &Path) -> Result<File, ProjectError> {
  let file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(DEFAULT_MODE)
    .open(path)
    .map_err(|error| ProjectError::io(format!("cannot create a file next to {}", target.display()), error))?;
  if let Ok(existing) = fs::metadata(target)
    && let Err(error) = file.set_permissions(existing.permissions())
  {
    // The empty file is of no use now; remove it before reporting.
    drop(fs::remove_file(path));
    return Err(ProjectError::io(
      format!("cannot copy the permissions of {}", target.display()),
      error,
    ));
  }
  Ok(file)
}

/// Makes the rename durable. The new file is already in place, so a failure here is not reported as a failed save.
fn sync_directory(target: &Path) {
  let directory = match target.parent() {
    Some(parent) if !parent.as_os_str().is_empty() => parent,
    _ => Path::new("."),
  };
  let synced: io::Result<()> = File::open(directory).and_then(|handle| handle.sync_all());
  drop(synced);
}
