//! T-26: autosave and recovery (AC-6.5): throttle, pruning, crash simulation, permissions, errors.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use daidalos_model::document::Document;

use super::support::{TempDir, plate, with_assets};
use crate::project::{Assets, Project};
use crate::recovery::{
  AutosaveConfig, Autosaver, RecoveryError, TickOutcome, delete_recovery, find_recoverable, recover, recovery_dir_in,
};

pub fn assets() -> Assets {
  let mut assets = Assets::new();
  assets.insert("part.step", b"ISO-10303-21; step data".to_vec());
  assets.insert("part.stl", vec![7; 300]);
  assets
}

pub fn config() -> AutosaveConfig {
  AutosaveConfig {
    app_version: Some("1.2.3".into()),
    ..AutosaveConfig::default()
  }
}

/// What a crash leaves: the files and the lock file of a process whose OS lock is gone.
///
/// Another test thread may be starting a STEP worker at the same moment; until that child has called `exec` it holds a
/// copy of every descriptor, including this lock, so the lock is only gone after it let go ([`wait_until_free`]).
pub fn crash(dir: &Path, autosaver: Autosaver) {
  let lock = dir.join(format!("{}.lock", autosaver.session()));
  autosaver.abandon();
  wait_until_free(&lock);
}

/// Waits (at most 10 s) until nobody holds the lock file any more.
pub fn wait_until_free(lock: &Path) {
  let free = || fs::File::open(lock).is_ok_and(|file| file.try_lock_shared().is_ok());
  let deadline = Instant::now() + Duration::from_secs(10);
  while !free() && Instant::now() < deadline {
    std::thread::sleep(Duration::from_millis(1));
  }
}

fn names_ending(dir: &TempDir, suffix: &str) -> Vec<String> {
  dir.names().into_iter().filter(|name| name.ends_with(suffix)).collect()
}

fn written(outcome: Result<TickOutcome, RecoveryError>) -> PathBuf {
  match outcome.unwrap() {
    TickOutcome::Written(path) => path,
    TickOutcome::Skipped => panic!("nothing was written"),
  }
}

#[test]
fn the_directory_follows_the_xdg_rule() {
  let state = Path::new("/state");
  let home = Path::new("/home/a");
  assert_eq!(
    recovery_dir_in(Some(state), Some(home)),
    Some("/state/daidalos/recovery".into())
  );
  assert_eq!(
    recovery_dir_in(None, Some(home)),
    Some("/home/a/.local/state/daidalos/recovery".into())
  );
  assert_eq!(
    recovery_dir_in(Some(Path::new("relative")), Some(home)),
    Some("/home/a/.local/state/daidalos/recovery".into())
  );
  assert_eq!(recovery_dir_in(None, None), None);
  assert_eq!(recovery_dir_in(None, Some(Path::new("home"))), None);
}

#[test]
fn a_clean_document_writes_nothing_and_the_first_dirty_tick_writes_at_once() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  let (document, _) = plate();
  assert_eq!(
    saver.tick(&document, &Assets::new(), false, start).unwrap(),
    TickOutcome::Skipped
  );
  assert!(names_ending(&dir, ".daidalos").is_empty());
  written(saver.tick(&document, &Assets::new(), true, start));
  assert_eq!(names_ending(&dir, ".daidalos").len(), 1);
}

#[test]
fn copies_are_written_at_most_once_per_interval() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  let at = |seconds: u64| start + Duration::from_secs(seconds);
  let (document, _) = plate();
  let none = Assets::new();
  written(saver.tick(&document, &none, true, at(0)));
  for seconds in [1, 30, 59] {
    assert_eq!(
      saver.tick(&document, &none, true, at(seconds)).unwrap(),
      TickOutcome::Skipped
    );
  }
  written(saver.tick(&document, &none, true, at(60)));
  assert_eq!(
    saver.tick(&document, &none, true, at(100)).unwrap(),
    TickOutcome::Skipped
  );
  // Clean in between: nothing is written, and the interval still counts from the last copy.
  assert_eq!(
    saver.tick(&document, &none, false, at(130)).unwrap(),
    TickOutcome::Skipped
  );
  written(saver.tick(&document, &none, true, at(130)));
  assert_eq!(names_ending(&dir, ".daidalos").len(), 3);
}

#[test]
fn the_interval_is_configurable() {
  let dir = TempDir::new();
  let config = AutosaveConfig {
    interval: Duration::from_secs(5),
    ..config()
  };
  let mut saver = Autosaver::new(dir.path(), config).unwrap();
  let start = Instant::now();
  let none = Assets::new();
  written(saver.tick(&Document::new(), &none, true, start));
  let early = saver.tick(&Document::new(), &none, true, start + Duration::from_secs(4));
  assert_eq!(early.unwrap(), TickOutcome::Skipped);
  written(saver.tick(&Document::new(), &none, true, start + Duration::from_secs(5)));
}

#[test]
fn only_the_newest_copies_of_the_session_are_kept_with_their_notes() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  let none = Assets::new();
  let mut paths = Vec::new();
  for round in 0..6 {
    let at = start + Duration::from_secs(round * 60);
    paths.push(written(saver.tick(&Document::new(), &none, true, at)));
  }
  let kept = names_ending(&dir, ".daidalos");
  assert_eq!(kept.len(), 3);
  assert_eq!(names_ending(&dir, ".daidalos.json").len(), 3);
  for path in &paths[3..] {
    assert!(path.exists());
  }
  for path in &paths[..3] {
    assert!(!path.exists());
  }
}

#[test]
fn another_session_s_files_are_not_pruned_or_discarded() {
  let dir = TempDir::new();
  let mut old = Autosaver::new(dir.path(), config()).unwrap();
  let old_copy = written(old.tick(&Document::new(), &Assets::new(), true, Instant::now()));
  crash(dir.path(), old);
  let mut current = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  for round in 0..5 {
    written(current.tick(
      &Document::new(),
      &Assets::new(),
      true,
      start + Duration::from_secs(round * 60),
    ));
  }
  current.discard().unwrap();
  assert!(old_copy.exists());
  assert_eq!(
    names_ending(&dir, ".daidalos"),
    [old_copy.file_name().unwrap().to_str().unwrap()]
  );
}

#[test]
fn discard_removes_the_copies_and_dropping_removes_the_lock() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  written(saver.tick(&Document::new(), &Assets::new(), true, start));
  written(saver.tick(&Document::new(), &Assets::new(), true, start + Duration::from_secs(60)));
  assert!(dir.names().len() >= 5, "two copies, two notes and the lock");
  saver.discard().unwrap();
  assert_eq!(dir.names().len(), 1, "only the lock is left: {:?}", dir.names());
  drop(saver);
  assert!(dir.names().is_empty());
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
}

#[test]
fn a_crash_leaves_a_copy_that_a_new_session_lists_and_recovers_identical() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  saver.set_original(Some("/home/a/models/Bracket v2.daidalos".into()));
  let (mut document, _) = plate();
  document.add_imported_step(None, "part.step".into()).unwrap();
  document
    .add_body(
      None,
      daidalos_model::document::BodyKind::Mesh {
        mesh: daidalos_model::document::MeshBody {
          asset: "part.stl".into(),
          vertices: 3,
          triangles: 1,
          unit: daidalos_model::expr::Unit::Mm,
          hash: 0,
        },
      },
    )
    .unwrap();
  let embedded = assets();
  let path = written(saver.tick(&document, &embedded, true, Instant::now()));
  // While the session runs, a second instance offers nothing.
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
  assert!(matches!(recover(&path), Err(RecoveryError::SessionAlive(_))));
  assert!(matches!(delete_recovery(&path), Err(RecoveryError::SessionAlive(_))));
  crash(dir.path(), saver);

  let found = find_recoverable(dir.path()).unwrap();
  assert_eq!(found.len(), 1);
  let file = &found[0];
  assert_eq!(file.path, path);
  assert_eq!(
    file.original_path.as_deref(),
    Some("/home/a/models/Bracket v2.daidalos")
  );
  assert_eq!(file.app_version.as_deref(), Some("1.2.3"));
  assert!(file.saved_at.is_some());
  assert_eq!(file.size, fs::metadata(&path).unwrap().len());
  assert!(path.file_name().unwrap().to_str().unwrap().contains("Bracket_v2"));

  let project = recover(&file.path).unwrap();
  assert_eq!(project.document, document);
  assert_eq!(project.assets, embedded);
  assert_eq!(project.app_version.as_deref(), Some("1.2.3"));

  delete_recovery(&file.path).unwrap();
  assert!(
    dir.names().is_empty(),
    "file, note and stale lock are gone: {:?}",
    dir.names()
  );
}

#[test]
fn a_lock_file_that_nobody_holds_is_a_dead_session_whatever_it_says() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  written(saver.tick(&Document::new(), &Assets::new(), true, Instant::now()));
  let lock = dir.file(format!("{}.lock", saver.session()));
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
  let session = saver.session().to_string();
  crash(dir.path(), saver);
  // The text is only a hint: our own pid in it does not make the session alive.
  fs::write(&lock, format!("{}\n", std::process::id())).unwrap();
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
  fs::write(&lock, b"\xff\xfe nonsense").unwrap();
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
  // No lock at all.
  fs::remove_file(&lock).unwrap();
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
  assert!(!session.is_empty());
}

#[test]
fn a_lock_held_through_another_handle_keeps_the_session_alive_until_it_is_dropped() {
  // What another instance in another process (or PID namespace) looks like: it holds the lock, we cannot see its pid.
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  written(saver.tick(&Document::new(), &Assets::new(), true, Instant::now()));
  let lock = dir.file(format!("{}.lock", saver.session()));
  crash(dir.path(), saver);
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
  fs::write(&lock, b"999999999\n").unwrap();
  let holder = fs::File::open(&lock).unwrap();
  holder.lock().unwrap();
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
  let path = dir.names().into_iter().find(|n| n.ends_with(".daidalos")).unwrap();
  assert!(matches!(recover(&dir.file(&path)), Err(RecoveryError::SessionAlive(_))));
  assert!(matches!(
    delete_recovery(&dir.file(&path)),
    Err(RecoveryError::SessionAlive(_))
  ));
  drop(holder);
  wait_until_free(&lock);
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
}

#[test]
fn a_removed_lock_file_is_made_again_before_the_next_copy() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  written(saver.tick(&Document::new(), &Assets::new(), true, start));
  let lock = dir.file(format!("{}.lock", saver.session()));
  fs::remove_file(&lock).unwrap();
  // Without a lock file the session looks gone to a second instance.
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
  written(saver.tick(&Document::new(), &Assets::new(), true, start + Duration::from_secs(60)));
  assert!(lock.exists());
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
}

#[test]
fn the_lock_of_a_running_session_keeps_it_alive() {
  let dir = TempDir::new();
  let mut first = Autosaver::new(dir.path(), config()).unwrap();
  let mut second = Autosaver::new(dir.path(), config()).unwrap();
  written(first.tick(&Document::new(), &Assets::new(), true, Instant::now()));
  written(second.tick(&Document::new(), &Assets::new(), true, Instant::now()));
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
  assert_ne!(first.session(), second.session());
}

#[test]
fn directory_and_files_are_private() {
  let outer = TempDir::new();
  let dir = outer.file("state/daidalos/recovery");
  let mut saver = Autosaver::new(&dir, config()).unwrap();
  written(saver.tick(&Document::new(), &Assets::new(), true, Instant::now()));
  let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
  assert_eq!(mode(&dir), 0o700);
  for entry in fs::read_dir(&dir).unwrap() {
    let entry = entry.unwrap();
    assert_eq!(mode(&entry.path()), 0o600, "{:?}", entry.file_name());
  }
}

#[test]
fn an_existing_open_directory_is_tightened() {
  let outer = TempDir::new();
  let dir = outer.file("recovery");
  fs::create_dir(&dir).unwrap();
  fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
  let _saver = Autosaver::new(&dir, config()).unwrap();
  assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn a_link_in_place_of_the_folder_is_refused() {
  let outer = TempDir::new();
  fs::create_dir(outer.file("real")).unwrap();
  symlink(outer.file("real"), outer.file("recovery")).unwrap();
  assert!(Autosaver::new(&outer.file("recovery"), config()).is_err());
  assert!(outer.names().contains(&"real".to_string()));
}

#[test]
fn a_write_failure_of_the_file_system_is_an_error_and_keeps_the_older_copies() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  let good = written(saver.tick(&Document::new(), &Assets::new(), true, start));
  let before = fs::read(&good).unwrap();
  fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
  // A superuser can write anyway; then there is nothing to check.
  if fs::File::create(dir.file("probe")).is_err() {
    let result = saver.tick(&Document::new(), &Assets::new(), true, start + Duration::from_secs(60));
    assert!(matches!(result, Err(RecoveryError::Project(_))), "{result:?}");
    assert_eq!(fs::read(&good).unwrap(), before);
    assert_eq!(fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777, 0o500);
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(names_ending(&dir, ".daidalos").len(), 1);
    assert!(
      dir.names().iter().all(|name| !name.ends_with(".tmp")),
      "{:?}",
      dir.names()
    );
  }
}

#[test]
fn a_document_that_cannot_be_written_is_an_error_and_keeps_the_older_copies() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  let good = written(saver.tick(&Document::new(), &Assets::new(), true, start));
  let before = fs::read(&good).unwrap();
  // The document refers to files that are not given: the writer refuses.
  let result = saver.tick(&with_assets(), &Assets::new(), true, start + Duration::from_secs(60));
  assert!(matches!(result, Err(RecoveryError::Project(_))), "{result:?}");
  assert_eq!(fs::read(&good).unwrap(), before);
  assert_eq!(names_ending(&dir, ".daidalos").len(), 1);
  assert!(
    dir.names().iter().all(|name| !name.ends_with(".tmp")),
    "{:?}",
    dir.names()
  );
  // The failed attempt counts for the interval: no retry a second later.
  let again = saver.tick(&with_assets(), &Assets::new(), true, start + Duration::from_secs(61));
  assert_eq!(again.unwrap(), TickOutcome::Skipped);
  // The next good document is written again.
  written(saver.tick(&Document::new(), &Assets::new(), true, start + Duration::from_secs(121)));
}

#[test]
fn a_folder_that_vanished_or_became_a_file_is_an_error_not_a_panic() {
  let outer = TempDir::new();
  let dir = outer.file("recovery");
  let mut saver = Autosaver::new(&dir, config()).unwrap();
  let start = Instant::now();
  fs::remove_dir_all(&dir).unwrap();
  // The folder is made again (a cleaned state directory); the lock is gone but the copy is written.
  written(saver.tick(&Document::new(), &Assets::new(), true, start));
  fs::remove_dir_all(&dir).unwrap();
  fs::write(&dir, b"in the way").unwrap();
  let result = saver.tick(&Document::new(), &Assets::new(), true, start + Duration::from_secs(60));
  assert!(result.is_err());
  assert_eq!(fs::read(&dir).unwrap(), b"in the way");
}

#[test]
fn a_path_that_is_a_file_cannot_start_a_session() {
  let outer = TempDir::new();
  let path = outer.file("file");
  fs::write(&path, b"x").unwrap();
  assert!(Autosaver::new(&path, config()).is_err());
  assert!(Autosaver::new(&path.join("below"), config()).is_err());
}

#[test]
fn file_names_are_safe_and_short() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let start = Instant::now();
  let long = format!("/tmp/../etc/{}\u{1F600}\n .daidalos", "x".repeat(300));
  let none = Assets::new();
  for (round, original) in [None, Some(PathBuf::from(&long)), Some(PathBuf::from("/"))]
    .into_iter()
    .enumerate()
  {
    saver.set_original(original);
    let at = start + Duration::from_secs(round as u64 * 60);
    let path = written(saver.tick(&Document::new(), &none, true, at));
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(name.len() <= 100, "{name}");
    assert!(
      name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
    );
    assert_eq!(path.parent().unwrap(), dir.path());
  }
  let found = find_recoverable(dir.path());
  assert!(found.unwrap().is_empty(), "the session is alive");
  let names = names_ending(&dir, ".daidalos");
  assert!(
    names.iter().any(|name| name.ends_with("-untitled.daidalos")),
    "{names:?}"
  );
}

#[test]
fn a_recovered_project_can_be_saved_again() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let (document, _) = plate();
  written(saver.tick(&document, &Assets::new(), true, Instant::now()));
  crash(dir.path(), saver);
  let found = find_recoverable(dir.path()).unwrap();
  let project: Project = recover(&found[0].path).unwrap();
  let target = dir.file("saved.daidalos");
  crate::project::write_project(&target, &project).unwrap();
  assert_eq!(crate::project::read_project(&target).unwrap().document, document);
}
