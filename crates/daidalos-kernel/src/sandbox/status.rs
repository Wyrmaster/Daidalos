//! Turning the way the worker ended into an error message.

use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

use crate::error::KernelError;

/// Longest worker message passed on, in characters.
const MAX_MESSAGE_CHARS: usize = 300;

/// A message from the worker made safe to show: lossy UTF-8, control characters replaced, trimmed and cut.
pub(super) fn sanitize(raw: &[u8]) -> String {
  let text: String = String::from_utf8_lossy(raw)
    .chars()
    .map(|ch| if ch.is_control() { ' ' } else { ch })
    .collect();
  let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
  if text.chars().count() > MAX_MESSAGE_CHARS {
    let cut: String = text.chars().take(MAX_MESSAGE_CHARS).collect();
    format!("{cut}...")
  } else {
    text
  }
}

/// The error for a worker that did not exit with status 0.
pub(super) fn failure(status: ExitStatus, stderr: &[u8]) -> KernelError {
  if let Some(signal) = status.signal() {
    return signal_error(signal);
  }
  let message = sanitize(stderr);
  if message.is_empty() {
    KernelError::new(format!(
      "the STEP reader failed (exit code {}); file refused",
      status.code().unwrap_or(-1)
    ))
  } else {
    KernelError::new(message)
  }
}

fn signal_error(signal: i32) -> KernelError {
  match signal {
    libc::SIGXCPU => KernelError::new("the STEP file needs too much processor time; file refused"),
    libc::SIGXFSZ => KernelError::new("the STEP file needs too much temporary disk space; file refused"),
    libc::SIGKILL => KernelError::new("the STEP reader was stopped (out of memory or killed); file refused"),
    other => KernelError::new(format!(
      "the STEP file crashed the reader (signal {other}); file refused"
    )),
  }
}
