//! A session is one running program. Its lock file `<session>.lock` is held open with an exclusive `flock` for as
//! long as the program runs, so a recovery file is offered only when its session is gone. The lock belongs to the open
//! file, not to a process id, so it works across PID namespaces (Flatpak) and dies with the process. The text in the
//! file (the process id) is only a hint for people.

use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::dir::FILE_MODE;
use super::error::RecoveryError;
use super::names::lock_name;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A random 16 digit hex id (process id, time, a counter and the hasher's per-run random keys).
pub(super) fn new_session_id() -> String {
  let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
  hasher.write_u32(std::process::id());
  hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
  let nanos = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map_or(0, |time| time.as_nanos());
  hasher.write_u128(nanos);
  format!("{:016x}", hasher.finish())
}

/// Creates the lock file, writes the hint and locks it; the file is removed again when that fails.
fn create_locked(path: &Path) -> Result<File, RecoveryError> {
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(FILE_MODE)
    .open(path)
    .map_err(|error| RecoveryError::io(format!("cannot create the session lock {}", path.display()), error))?;
  let locked = file
    .write_all(format!("{}\n", std::process::id()).as_bytes())
    .and_then(|()| file.try_lock().map_err(std::io::Error::from));
  if let Err(error) = locked {
    drop(fs::remove_file(path));
    return Err(RecoveryError::io(
      format!("cannot lock the session lock {}", path.display()),
      error,
    ));
  }
  Ok(file)
}

/// The lock of a running session. Dropping it (a clean close or an unwinding panic) removes the file; a crash
/// releases the OS lock and leaves the file, which [`is_alive`] then finds unlocked.
#[derive(Debug)]
pub(super) struct SessionLock {
  path: PathBuf,
  file: File,
  keep: bool,
}

impl SessionLock {
  pub fn acquire(dir: &Path, session: &str) -> Result<Self, RecoveryError> {
    let path = dir.join(lock_name(session));
    let file = create_locked(&path)?;
    Ok(Self {
      path,
      file,
      keep: false,
    })
  }

  /// Makes the lock file exist again when something removed it (a cleaned state folder, another instance's sweep): the
  /// old file is unlinked, so without a new one this session would look gone.
  pub fn ensure(&mut self) -> Result<(), RecoveryError> {
    if fs::symlink_metadata(&self.path).is_err() {
      self.file = create_locked(&self.path)?;
    }
    Ok(())
  }

  /// Gives up the OS lock but leaves the file, as a crash does.
  #[cfg(test)]
  pub fn abandon(mut self) {
    self.keep = true;
  }
}

impl Drop for SessionLock {
  fn drop(&mut self) {
    if !self.keep {
      // The file may be gone already; there is nobody to tell.
      drop(fs::remove_file(&self.path));
    }
  }
}

/// Opens the lock file of `session` for reading: `Ok(None)` when there is none.
fn open_lock(dir: &Path, session: &str) -> std::io::Result<Option<File>> {
  match OpenOptions::new()
    .read(true)
    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
    .open(dir.join(lock_name(session)))
  {
    Ok(file) => Ok(Some(file)),
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
    Err(error) => Err(error),
  }
}

/// Whether the session still runs: its lock file is locked by somebody. No lock file means gone. Everything that is
/// not clear (a link or folder in place of the file, no permission, a file system without locks) counts as alive:
/// better to offer nothing than to take over a running session's file.
pub(super) fn is_alive(dir: &Path, session: &str) -> bool {
  match open_lock(dir, session) {
    Ok(None) => false,
    Ok(Some(file)) => match file.try_lock_shared() {
      Ok(()) => !file.metadata().is_ok_and(|metadata| metadata.is_file()),
      Err(_) => true,
    },
    Err(_) => true,
  }
}

/// Removes the lock of a session that is gone (does nothing for a running one).
pub(super) fn remove_stale_lock(dir: &Path, session: &str) {
  if !is_alive(dir, session) {
    drop(fs::remove_file(dir.join(lock_name(session))));
  }
}
