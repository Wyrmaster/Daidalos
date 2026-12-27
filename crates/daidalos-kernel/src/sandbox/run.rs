//! Starting the worker, feeding it and supervising it.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::config::WorkerConfig;
use super::limits::{self, Limits};
use super::status;
use crate::error::{KernelError, KernelResult};

/// How much of the worker's error output is kept.
const STDERR_KEEP: u64 = 4096;
/// How often the supervisor looks at the worker.
const POLL: Duration = Duration::from_millis(2);
/// Environment variables that survive the clearing (the loader and OpenCascade need them).
const KEPT_ENV: &[&str] = &["LD_LIBRARY_PATH"];

static RUN_COUNTER: AtomicU64 = AtomicU64::new(0);

/// How the supervised worker ended.
enum Ended {
  Exited(ExitStatus),
  TimedOut,
  TooMuchOutput,
  Cancelled,
}

/// The private folder of one run (mode 0700, the worker's `TMPDIR`). The worker's temporary copy of the input lives
/// there and a killed worker cannot clean up after itself, so the whole folder is removed when this is dropped, on
/// every outcome (including a panic).
struct RunDir {
  path: PathBuf,
}

impl RunDir {
  fn create(root: Option<&Path>) -> KernelResult<Self> {
    let root = root.map_or_else(std::env::temp_dir, Path::to_path_buf);
    let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
    for _ in 0..16 {
      let path = root.join(format!("daidalos-step-run-{}", unpredictable_name()));
      // Not recursive: an existing name is an error, so the folder is always new and private.
      match fs::DirBuilder::new().mode(0o700).create(&path) {
        Ok(()) => return Ok(Self { path }),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = error,
        Err(error) => return Err(run_dir_error(&error)),
      }
    }
    Err(run_dir_error(&last))
  }
}

impl Drop for RunDir {
  fn drop(&mut self) {
    // Nothing to do when the folder is already gone.
    let _ = fs::remove_dir_all(&self.path);
  }
}

fn run_dir_error(error: &io::Error) -> KernelError {
  KernelError::new(format!(
    "cannot create a private temporary folder for the STEP worker: {error}"
  ))
}

/// Random hex from the system, with pid, counter and time as a fallback.
fn unpredictable_name() -> String {
  let mut random = [0_u8; 8];
  let from_system = fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut random));
  let nanos = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |elapsed| elapsed.as_nanos());
  let counter = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
  let mixed = u64::from_le_bytes(random) ^ (nanos as u64) ^ (u64::from(std::process::id()) << 32) ^ counter;
  match from_system {
    Ok(()) => format!("{mixed:016x}"),
    Err(_) => format!("{:016x}", mixed ^ counter.rotate_left(17)),
  }
}

/// Runs `program` with `input` on stdin and returns its stdout when it exits with status 0. `cancel` kills the worker
/// when it turns true.
pub(super) fn run_worker(
  program: &Path,
  config: &WorkerConfig,
  input: &[u8],
  cancel: Option<&AtomicBool>,
) -> KernelResult<Vec<u8>> {
  let run_dir = RunDir::create(config.temp_root.as_deref())?;
  let mut child = spawn(program, config, &run_dir.path)?;
  let (stdin, stdout, stderr) = match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
    (Some(stdin), Some(stdout), Some(stderr)) => (stdin, stdout, stderr),
    _ => {
      stop(&mut child);
      return Err(KernelError::new("cannot connect to the STEP worker"));
    }
  };
  let overflow = AtomicBool::new(false);
  let (ended, output, errors, fed) = thread::scope(|scope| {
    // The writer thread keeps the pipe from deadlocking when the worker writes before it has read everything.
    let feeder = scope.spawn(move || feed(stdin, input));
    let output = scope.spawn(|| read_output(stdout, config.max_output_bytes, &overflow));
    let errors = scope.spawn(move || read_errors(stderr));
    let ended = supervise(&mut child, config.timeout, &overflow, cancel);
    (ended, output.join(), errors.join(), feeder.join())
  });
  drop(run_dir);
  if fed.is_err() {
    return Err(KernelError::new("the thread feeding the STEP worker failed"));
  }
  conclude(
    ended,
    overflow.load(Ordering::SeqCst),
    output.unwrap_or_default(),
    errors.unwrap_or_default(),
    config,
  )
}

fn spawn(program: &Path, config: &WorkerConfig, run_dir: &Path) -> KernelResult<Child> {
  let mut command = Command::new(program);
  command
    .args(&config.args)
    .env_clear()
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .process_group(0);
  for name in KEPT_ENV {
    if let Some(value) = std::env::var_os(name) {
      command.env(name, value);
    }
  }
  command.env("TMPDIR", run_dir);
  command.envs(config.env.iter().map(|(name, value)| (name, value)));
  let mut child = command
    .spawn()
    .map_err(|error| KernelError::new(format!("cannot start the STEP worker {}: {error}", program.display())))?;
  let wanted = Limits {
    memory_bytes: config.memory_limit_bytes,
    cpu_seconds: config.cpu_limit_seconds,
  };
  // A worker that has already ended (and is not reaped yet) cannot be limited any more, nor does it need to be.
  let limited = limits::apply(child.id(), wanted);
  if let Err(error) = limited
    && !matches!(child.try_wait(), Ok(Some(_)))
  {
    stop(&mut child);
    return Err(KernelError::new(format!("cannot limit the STEP worker: {error}")));
  }
  Ok(child)
}

/// Writes the input and closes the pipe. A worker that exits early makes this fail, which is not an error here.
fn feed(mut stdin: ChildStdin, input: &[u8]) {
  drop(stdin.write_all(input));
}

/// Reads at most `max` bytes (plus one to notice an overflow). On overflow it stops reading and raises the flag.
fn read_output(stdout: impl Read, max: u64, overflow: &AtomicBool) -> Vec<u8> {
  let mut bytes = Vec::new();
  drop(stdout.take(max.saturating_add(1)).read_to_end(&mut bytes));
  if bytes.len() as u64 > max {
    overflow.store(true, Ordering::SeqCst);
    bytes.clear();
  }
  bytes
}

/// Keeps the start of the error output and drains the rest so the worker never blocks on a full pipe.
fn read_errors(mut stderr: impl Read) -> Vec<u8> {
  let mut bytes = Vec::new();
  drop((&mut stderr).take(STDERR_KEEP).read_to_end(&mut bytes));
  drop(io::copy(&mut stderr, &mut io::sink()));
  bytes
}

/// Waits for the worker; kills it (with its process group) on timeout, cancel, output overflow or when waiting fails.
/// The child is always reaped, so no zombie stays behind.
fn supervise(
  child: &mut Child,
  timeout: Duration,
  overflow: &AtomicBool,
  cancel: Option<&AtomicBool>,
) -> io::Result<Ended> {
  let deadline = Instant::now() + timeout;
  loop {
    match child.try_wait() {
      Ok(Some(status)) => return Ok(Ended::Exited(status)),
      Ok(None) => {}
      Err(error) => {
        stop(child);
        return Err(error);
      }
    }
    let ended = if overflow.load(Ordering::SeqCst) {
      Some(Ended::TooMuchOutput)
    } else if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
      Some(Ended::Cancelled)
    } else if Instant::now() >= deadline {
      Some(Ended::TimedOut)
    } else {
      None
    };
    if let Some(ended) = ended {
      stop(child);
      return Ok(ended);
    }
    thread::sleep(POLL);
  }
}

/// Kills the worker's process group and reaps the worker.
fn stop(child: &mut Child) {
  // SAFETY: `killpg` takes plain integers. The child leads its own group (`process_group(0)`) and is not reaped yet,
  // so its pid cannot belong to anything else. A pid that does not fit an `i32` cannot exist, the call then fails.
  unsafe {
    libc::killpg(i32::try_from(child.id()).unwrap_or(-1), libc::SIGKILL);
  }
  drop(child.kill());
  drop(child.wait());
}

fn conclude(
  ended: io::Result<Ended>,
  overflow: bool,
  output: Vec<u8>,
  errors: Vec<u8>,
  config: &WorkerConfig,
) -> KernelResult<Vec<u8>> {
  let ended = match ended {
    Ok(Ended::Exited(_)) if overflow => Ok(Ended::TooMuchOutput),
    other => other,
  };
  match ended {
    Err(error) => Err(KernelError::new(format!("cannot supervise the STEP worker: {error}"))),
    Ok(Ended::Cancelled) => Err(KernelError::new("reading the STEP file was cancelled")),
    Ok(Ended::TimedOut) => Err(KernelError::new(format!(
      "reading the STEP file took longer than {} seconds; file refused",
      config.timeout.as_secs()
    ))),
    Ok(Ended::TooMuchOutput) => Err(KernelError::new(format!(
      "the STEP reader produced more than {} MB; file refused",
      config.max_output_bytes / (1024 * 1024)
    ))),
    Ok(Ended::Exited(exit)) if exit.success() => Ok(output),
    Ok(Ended::Exited(exit)) => Err(status::failure(exit, &errors)),
  }
}
