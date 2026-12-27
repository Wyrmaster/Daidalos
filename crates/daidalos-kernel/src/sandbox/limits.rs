//! Resource limits for the worker, set from the parent right after the start.
//!
//! The limits are applied with `prlimit` on the child's pid instead of a `pre_exec` hook: a hook forces `fork`, and a
//! forked child that has not called `exec` yet holds copies of every file descriptor of the parent, among them the
//! `flock` locks of the autosave sessions (the std library may still fork for other options such as the process
//! group, then that window is only as long as the fork-to-exec time). The worker reads its input only after the limits
//! are set, so nothing it parses runs unlimited.
//!
//! Limits: address space, processor time, no core dump, file size (the temporary copy of the input and the output),
//! open files. There is deliberately no `RLIMIT_NPROC`: the kernel counts it per user, so a small value would stop
//! the worker's threads whenever the user already runs many processes. There is also no seccomp, Landlock or network
//! isolation; that residual risk is accepted (see the README).

use std::io;

use crate::step::MAX_STEP_FILE_BYTES;

/// Room above the largest STEP file for the headers and the writer's output.
const FILE_SIZE_MARGIN: u64 = 64 * 1024 * 1024;
/// Open files of the worker (OpenCascade needs a handful).
const OPEN_FILES: u64 = 256;

/// What the child process is allowed to use.
#[derive(Clone, Copy)]
pub(super) struct Limits {
  pub memory_bytes: u64,
  pub cpu_seconds: u64,
}

/// Sets the limits of the child with this pid (which must be a child that was not reaped yet).
pub(super) fn apply(pid: u32, limits: Limits) -> io::Result<()> {
  let pid = libc::pid_t::try_from(pid).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
  set(pid, libc::RLIMIT_AS as libc::c_int, limits.memory_bytes)?;
  set(pid, libc::RLIMIT_CPU as libc::c_int, limits.cpu_seconds)?;
  set(pid, libc::RLIMIT_CORE as libc::c_int, 0)?;
  set(
    pid,
    libc::RLIMIT_FSIZE as libc::c_int,
    MAX_STEP_FILE_BYTES + FILE_SIZE_MARGIN,
  )?;
  set(pid, libc::RLIMIT_NOFILE as libc::c_int, OPEN_FILES)
}

/// Sets soft and hard limit to `wanted`, or to the inherited hard limit when that is lower.
fn set(pid: libc::pid_t, resource: libc::c_int, wanted: u64) -> io::Result<()> {
  let mut current = libc::rlimit {
    rlim_cur: 0,
    rlim_max: 0,
  };
  // SAFETY: `current` is a valid, writable `rlimit`; a null new limit only reads.
  if unsafe { libc::prlimit(pid, resource as _, std::ptr::null(), &mut current) } != 0 {
    return Err(io::Error::last_os_error());
  }
  let value = wanted.min(current.rlim_max);
  let new = libc::rlimit {
    rlim_cur: value,
    rlim_max: value,
  };
  // SAFETY: `new` is a valid `rlimit`; lowering limits of a child of the same user needs no privilege, and a null old
  // limit is allowed.
  if unsafe { libc::prlimit(pid, resource as _, &new, std::ptr::null_mut()) } != 0 {
    return Err(io::Error::last_os_error());
  }
  Ok(())
}
