//! Where the recovery files live.

use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, Permissions};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use super::error::RecoveryError;

pub(super) const DIR_MODE: u32 = 0o700;
pub(super) const FILE_MODE: u32 = 0o600;

/// `<state home>/daidalos/recovery`, where the state home is `state_home` when it is an absolute path (the XDG rule),
/// else `<home>/.local/state`. `None` when neither is usable.
pub fn recovery_dir_in(state_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
  let base = match state_home {
    Some(path) if path.is_absolute() => path.to_path_buf(),
    _ => home.filter(|path| path.is_absolute())?.join(".local/state"),
  };
  Some(base.join("daidalos").join("recovery"))
}

/// The recovery directory from `$XDG_STATE_HOME` and `$HOME`.
pub fn default_recovery_dir() -> Option<PathBuf> {
  let state_home = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
  let home = std::env::var_os("HOME").map(PathBuf::from);
  recovery_dir_in(state_home.as_deref(), home.as_deref())
}

/// The user id of this process.
pub(super) fn euid() -> u32 {
  // SAFETY: `geteuid` has no arguments, no failure and no side effects.
  unsafe { libc::geteuid() }
}

/// Creates the directory (and its parents) and makes it private to the user: group and other rights are removed
/// (a folder that is more closed already, like 0500, is left as it is). A link at the end or a folder of another
/// user is refused.
pub(super) fn ensure_private_dir(dir: &Path) -> Result<(), RecoveryError> {
  let context = || format!("cannot prepare the recovery folder {}", dir.display());
  DirBuilder::new()
    .recursive(true)
    .mode(DIR_MODE)
    .create(dir)
    .map_err(|error| RecoveryError::io(context(), error))?;
  let metadata = fs::symlink_metadata(dir).map_err(|error| RecoveryError::io(context(), error))?;
  if !metadata.is_dir() || metadata.uid() != euid() {
    return Err(RecoveryError::NotRecoveryFile(dir.display().to_string()));
  }
  let mode = metadata.permissions().mode() & 0o777;
  if mode & 0o077 != 0 {
    fs::set_permissions(dir, Permissions::from_mode(mode & DIR_MODE))
      .map_err(|error| RecoveryError::io(context(), error))?;
  }
  Ok(())
}

/// Opens a plain file for reading once, without following a link, and checks the open handle: a regular file owned
/// by this user that no group or other user can access (the files are written 0600). `None` for anything else, also
/// when it cannot be opened. All reading of recovery files goes through this handle.
pub(super) fn open_private(path: &Path) -> Option<(File, Metadata)> {
  let file = OpenOptions::new()
    .read(true)
    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
    .open(path)
    .ok()?;
  let metadata = file.metadata().ok()?;
  let plain = metadata.is_file() && metadata.uid() == euid() && metadata.mode() & 0o077 == 0;
  plain.then_some((file, metadata))
}
