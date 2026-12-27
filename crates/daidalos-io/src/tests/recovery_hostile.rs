//! T-26: a recovery folder full of odd things: links, foreign files, garbage, huge numbers of files.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::time::Instant;

use daidalos_model::document::Document;

use super::recovery::{assets, config, crash};
use super::support::TempDir;
use crate::project::Assets;
use crate::recovery::{
  Autosaver, MAX_LISTED, MAX_SCANNED_ENTRIES, RecoveryError, TickOutcome, delete_recovery, find_recoverable, recover,
};

const GONE: &str = "0123456789abcdef";

/// A file like the autosaver writes it: private to the user.
fn put(path: impl AsRef<Path>, content: impl AsRef<[u8]>) {
  fs::write(path.as_ref(), content).unwrap();
  fs::set_permissions(path.as_ref(), fs::Permissions::from_mode(0o600)).unwrap();
}

fn recovery_name(session: &str, number: u32, label: &str) -> String {
  format!("{session}-{number:06}-{label}.daidalos")
}

/// A recovery copy of a crashed session and its path.
fn crashed_copy(dir: &TempDir) -> std::path::PathBuf {
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let outcome = saver.tick(&Document::new(), &assets(), true, Instant::now());
  let TickOutcome::Written(path) = outcome.unwrap() else {
    panic!("not written");
  };
  crash(dir.path(), saver);
  path
}

fn valid_bytes(path: &Path) -> Vec<u8> {
  fs::read(path).unwrap()
}

#[test]
fn a_missing_directory_has_nothing_to_recover() {
  let dir = TempDir::new();
  assert!(find_recoverable(&dir.file("nowhere")).unwrap().is_empty());
}

#[test]
fn foreign_files_links_and_folders_are_ignored() {
  let dir = TempDir::new();
  let good = crashed_copy(&dir);
  let bytes = valid_bytes(&good);
  put(dir.file("notes.txt"), b"hello");
  put(dir.file("project.daidalos"), &bytes);
  put(dir.file(recovery_name("ZZZZZZZZZZZZZZZZ", 1, "x")), &bytes);
  put(dir.file(recovery_name(GONE, 1, "bad name")), &bytes);
  put(dir.file(format!("{GONE}-1-x.daidalos")), &bytes);
  put(dir.file(format!("{GONE}-000001-.daidalos")), &bytes);
  put(dir.file(format!("{GONE}-00000a-x.daidalos")), &bytes);
  symlink(&good, dir.file(recovery_name(GONE, 2, "link"))).unwrap();
  symlink("/etc/passwd", dir.file(recovery_name(GONE, 3, "passwd"))).unwrap();
  symlink("/nonexistent", dir.file(recovery_name(GONE, 4, "dangling"))).unwrap();
  fs::create_dir(dir.file(recovery_name(GONE, 5, "folder"))).unwrap();
  let found = find_recoverable(dir.path()).unwrap();
  assert_eq!(found.len(), 1, "{found:?}");
  assert_eq!(found[0].path, good);
}

#[test]
fn links_and_foreign_names_cannot_be_recovered_or_deleted() {
  let dir = TempDir::new();
  let good = crashed_copy(&dir);
  let link = dir.file(recovery_name(GONE, 2, "link"));
  symlink(&good, &link).unwrap();
  let foreign = dir.file("project.daidalos");
  put(&foreign, valid_bytes(&good));
  for path in [&link, &foreign, &dir.file("nothing"), Path::new("/etc/passwd")] {
    assert!(
      matches!(recover(path), Err(RecoveryError::NotRecoveryFile(_))),
      "{path:?}"
    );
    assert!(
      matches!(delete_recovery(path), Err(RecoveryError::NotRecoveryFile(_))),
      "{path:?}"
    );
  }
  assert!(link.exists() && foreign.exists() && good.exists());
}

#[test]
fn damaged_and_hostile_copies_are_listed_but_refused_when_read() {
  let dir = TempDir::new();
  let good = crashed_copy(&dir);
  let bytes = valid_bytes(&good);
  let truncated = dir.file(recovery_name(GONE, 1, "truncated"));
  put(&truncated, &bytes[..bytes.len() / 2]);
  let garbage = dir.file(recovery_name(GONE, 2, "garbage"));
  put(&garbage, vec![0xAB; 5000]);
  let empty = dir.file(recovery_name(GONE, 3, "empty"));
  put(&empty, b"");
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 4);
  for path in [&truncated, &garbage, &empty] {
    assert!(matches!(recover(path), Err(RecoveryError::Project(_))), "{path:?}");
  }
  assert!(recover(&good).is_ok());
  // A refused copy can still be thrown away.
  delete_recovery(&garbage).unwrap();
  assert!(!garbage.exists());
}

#[test]
fn notes_are_only_hints() {
  let dir = TempDir::new();
  let good = crashed_copy(&dir);
  let note = dir.file(format!("{}.json", good.file_name().unwrap().to_str().unwrap()));
  for content in [
    b"not json".to_vec(),
    b"[1,2,3]".to_vec(),
    br#"{"original_path": 5, "saved_at": "x", "app_version": []}"#.to_vec(),
    vec![b'x'; 200_000],
    format!(r#"{{"original_path": "{}"}}"#, "p".repeat(100_000)).into_bytes(),
    b"\xff\xfe\x00".to_vec(),
  ] {
    put(&note, &content);
    let found = find_recoverable(dir.path()).unwrap();
    assert_eq!(found.len(), 1);
    let shown = found[0].original_path.as_deref().unwrap_or("");
    assert!(shown.chars().count() <= 1024);
  }
  put(&note, r#"{"original_path": "a\u0007b\nc", "app_version": "v\u001b1"}"#);
  let found = find_recoverable(dir.path()).unwrap();
  assert_eq!(found[0].original_path.as_deref(), Some("abc"));
  assert_eq!(found[0].app_version.as_deref(), Some("v1"));
  fs::remove_file(&note).unwrap();
  let found = find_recoverable(dir.path()).unwrap();
  assert_eq!(found.len(), 1);
  assert_eq!(found[0].original_path, None);
  assert!(found[0].saved_at.is_some(), "the file's time is the fallback");
  symlink("/etc/passwd", &note).unwrap();
  assert_eq!(find_recoverable(dir.path()).unwrap()[0].original_path, None);
}

#[test]
fn a_huge_number_of_files_is_cut_not_followed() {
  let dir = TempDir::new();
  for number in 0..(MAX_SCANNED_ENTRIES + 300) {
    put(dir.file(format!("junk{number}.tmp")), b"");
  }
  let started = Instant::now();
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
  assert!(started.elapsed().as_secs() < 20);
}

#[test]
fn only_the_newest_files_are_listed() {
  let dir = TempDir::new();
  let bytes = valid_bytes(&crashed_copy(&dir));
  for number in 1..=(MAX_LISTED as u32 + 50) {
    put(dir.file(recovery_name(GONE, number, "copy")), &bytes);
  }
  let found = find_recoverable(dir.path()).unwrap();
  assert_eq!(found.len(), MAX_LISTED);
  assert!(found.windows(2).all(|pair| pair[0].saved_at >= pair[1].saved_at));
}

#[test]
fn a_folder_or_link_in_place_of_a_lock_counts_as_alive() {
  let dir = TempDir::new();
  let good = crashed_copy(&dir);
  let bytes = valid_bytes(&good);
  fs::create_dir(dir.file(format!("{GONE}.lock"))).unwrap();
  put(dir.file(recovery_name(GONE, 1, "x")), &bytes);
  // Not clear: better to offer nothing than to take over a running session's file.
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
}

#[test]
fn an_unwritable_first_copy_leaves_no_file() {
  // A document that refers to files that are not embedded is refused by the writer: no copy, no temporary file.
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  let result = saver.tick(&super::support::with_assets(), &Assets::new(), true, Instant::now());
  assert!(result.is_err());
  assert!(dir.names().iter().all(|name| !name.ends_with(".daidalos")));
}

#[test]
fn copies_that_others_could_read_or_that_were_made_by_hand_are_skipped() {
  let dir = TempDir::new();
  let good = crashed_copy(&dir);
  let open = dir.file(recovery_name(GONE, 1, "open"));
  fs::write(&open, valid_bytes(&good)).unwrap();
  fs::set_permissions(&open, fs::Permissions::from_mode(0o644)).unwrap();
  assert_eq!(find_recoverable(dir.path()).unwrap().len(), 1);
  assert!(matches!(recover(&open), Err(RecoveryError::NotRecoveryFile(_))));
}

#[test]
fn invisible_formatting_characters_are_dropped_from_the_note() {
  let dir = TempDir::new();
  let good = crashed_copy(&dir);
  let note = dir.file(format!("{}.json", good.file_name().unwrap().to_str().unwrap()));
  put(&note, r#"{"original_path": "a\u202Eb\u200Bc\ufeffd\u2066e"}"#);
  assert_eq!(
    find_recoverable(dir.path()).unwrap()[0].original_path.as_deref(),
    Some("abcde")
  );
}

#[test]
fn the_sessions_own_files_are_found_among_any_number_of_foreign_ones() {
  let dir = TempDir::new();
  let mut saver = Autosaver::new(dir.path(), config()).unwrap();
  for number in 0..(MAX_SCANNED_ENTRIES + 200) {
    put(dir.file(format!("a-junk{number}")), b"");
  }
  let start = Instant::now();
  for round in 0..5 {
    let at = start + std::time::Duration::from_secs(round * 60);
    assert!(matches!(
      saver.tick(&Document::new(), &Assets::new(), true, at).unwrap(),
      TickOutcome::Written(_)
    ));
  }
  let copies = dir
    .names()
    .into_iter()
    .filter(|name| name.ends_with(".daidalos"))
    .count();
  assert_eq!(copies, 3);
  saver.discard().unwrap();
  assert!(dir.names().iter().all(|name| !name.ends_with(".daidalos")));
}

#[test]
fn temporary_files_of_dead_sessions_are_swept_and_nothing_else() {
  let dir = TempDir::new();
  let tmp = |session: &str, pid: u32| format!(".{session}-000001-x.daidalos.{pid}.7.tmp");
  let dead = dir.file(tmp(GONE, 1));
  let sidecar = dir.file(format!(".{GONE}-000001-x.daidalos.json.1.8.tmp"));
  let foreign = [
    dir.file(".other.tmp"),
    dir.file(format!(".{GONE}x-000001-x.daidalos.1.7.tmp")),
    dir.file(format!(".{GONE}-000001-x.daidalos.1.7.tmpx")),
    dir.file(format!("{GONE}-000001-x.daidalos.1.7.tmp")),
  ];
  for path in [&dead, &sidecar] {
    put(path, b"half");
  }
  for path in &foreign {
    put(path, b"mine");
  }
  let mut live = Autosaver::new(dir.path(), config()).unwrap();
  let live_tmp = dir.file(tmp(live.session(), 2));
  put(&live_tmp, b"being written");
  assert!(!dead.exists() && !sidecar.exists());
  assert!(find_recoverable(dir.path()).unwrap().is_empty());
  assert!(live_tmp.exists(), "the file of a running session stays");
  assert!(foreign.iter().all(|path| path.exists()));
  live.discard().unwrap();
}
