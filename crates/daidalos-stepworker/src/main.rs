//! `daidalos-stepworker`: reads one STEP file from stdin and writes the checked solids back to stdout as a clean STEP
//! file. Started by the kernel's `read_step_sandboxed` with resource limits; a crash of OpenCascade on a damaged file
//! ends only this process. Errors go to stderr with exit code 1.

mod hooks;

use std::io::{Read, Write};
use std::process::ExitCode;

use daidalos_kernel::{Kernel, MAX_STEP_FILE_BYTES, Shape};

fn read_input() -> Result<Vec<u8>, String> {
  let mut bytes = Vec::new();
  std::io::stdin()
    .lock()
    .take(MAX_STEP_FILE_BYTES + 1)
    .read_to_end(&mut bytes)
    .map_err(|error| format!("cannot read the STEP file: {error}"))?;
  Ok(bytes)
}

fn convert(input: &[u8]) -> Result<Vec<u8>, String> {
  let kernel = Kernel::lock();
  let solids = kernel
    .read_step_bytes_unsandboxed(input)
    .map_err(|error| error.message().to_string())?;
  let shapes: Vec<&Shape> = solids.iter().collect();
  let output = kernel
    .write_step_bytes(&shapes)
    .map_err(|error| error.message().to_string())?;
  // Read the reply once more here: if our own writer's output could crash the reader, this process dies, not the
  // application that will read it.
  let again = kernel.read_step_bytes_unsandboxed(&output).map_err(|error| {
    format!(
      "the re-exported file cannot be read back: {error}",
      error = error.message()
    )
  })?;
  if again.len() == shapes.len() {
    Ok(output)
  } else {
    Err(format!(
      "the re-exported file has {} solids instead of {}",
      again.len(),
      shapes.len()
    ))
  }
}

fn run() -> Result<(), String> {
  let input = read_input()?;
  if let Some(reply) = hooks::replace_work()? {
    return write_output(&reply);
  }
  write_output(&convert(&input)?)
}

fn write_output(bytes: &[u8]) -> Result<(), String> {
  let mut stdout = std::io::stdout().lock();
  stdout
    .write_all(bytes)
    .and_then(|()| stdout.flush())
    .map_err(|error| format!("cannot write the reply: {error}"))
}

/// Closes every descriptor above stderr that the parent may have leaked (std opens its own with close-on-exec).
fn close_inherited_descriptors() {
  // SAFETY: `close_range` takes plain integers; descriptors 0 to 2 stay open and nothing else is in use yet. A failure
  // (an old kernel) only means nothing is closed.
  unsafe {
    libc::syscall(libc::SYS_close_range, 3_u32, u32::MAX, 0_u32);
  }
}

fn main() -> ExitCode {
  close_inherited_descriptors();
  match run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(message) => {
      eprintln!("{message}");
      ExitCode::from(1)
    }
  }
}
