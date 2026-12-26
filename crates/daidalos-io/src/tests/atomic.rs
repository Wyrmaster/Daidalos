//! Atomic writing: a failure leaves the old file whole and no temporary file behind.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;

use super::support::{TempDir, small_project};
use crate::project::atomic::write_atomically;
use crate::project::{Project, ProjectError, read_project, write_project};
use daidalos_model::document::Document;

#[test]
fn an_existing_file_is_replaced() {
  let dir = TempDir::new();
  let path = dir.file("a.daidalos");
  write_project(&path, &Project::new(Document::new())).unwrap();
  write_project(&path, &small_project()).unwrap();
  assert_eq!(read_project(&path).unwrap(), small_project());
  assert_eq!(dir.names(), ["a.daidalos"]);
}

#[test]
fn a_failure_while_writing_keeps_the_old_file_and_removes_the_temporary_one() {
  let dir = TempDir::new();
  let path = dir.file("keep.txt");
  fs::write(&path, b"old content").unwrap();
  let result = write_atomically(&path, |file| {
    file.write_all(b"half of the new con").unwrap();
    Err(ProjectError::Invalid("injected failure".into()))
  });
  assert!(matches!(result, Err(ProjectError::Invalid(_))));
  assert_eq!(fs::read(&path).unwrap(), b"old content");
  assert_eq!(dir.names(), ["keep.txt"]);
}

#[test]
fn a_successful_write_replaces_the_content_completely() {
  let dir = TempDir::new();
  let path = dir.file("keep.txt");
  fs::write(&path, b"old content that is longer than the new one").unwrap();
  write_atomically(&path, |file| {
    file.write_all(b"new").map_err(|error| ProjectError::io("test", error))
  })
  .unwrap();
  assert_eq!(fs::read(&path).unwrap(), b"new");
  assert_eq!(dir.names(), ["keep.txt"]);
}

#[test]
fn a_read_only_folder_fails_and_keeps_the_old_file() {
  let dir = TempDir::new();
  let path = dir.file("a.daidalos");
  write_project(&path, &Project::new(Document::new())).unwrap();
  let old = fs::read(&path).unwrap();
  fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
  // A superuser can write anyway; then there is nothing to check.
  let blocked = fs::File::create(dir.file("probe")).is_err();
  let result = write_project(&path, &small_project());
  fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
  if blocked {
    assert!(matches!(result, Err(ProjectError::Io { .. })), "{result:?}");
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(dir.names(), ["a.daidalos"]);
  }
}

#[test]
fn a_target_that_cannot_be_replaced_leaves_no_temporary_file() {
  let dir = TempDir::new();
  let target = dir.file("folder.daidalos");
  fs::create_dir(&target).unwrap();
  fs::write(target.join("inner"), b"x").unwrap();
  let result = write_project(&target, &small_project());
  assert!(matches!(result, Err(ProjectError::Io { .. })), "{result:?}");
  assert_eq!(dir.names(), ["folder.daidalos"]);
}

#[test]
fn a_project_that_cannot_be_written_never_touches_the_file() {
  let dir = TempDir::new();
  let path = dir.file("a.daidalos");
  write_project(&path, &Project::new(Document::new())).unwrap();
  let old = fs::read(&path).unwrap();
  let mut broken = small_project();
  broken.assets.remove("part.step");
  assert!(matches!(
    write_project(&path, &broken),
    Err(ProjectError::MissingAsset(_))
  ));
  assert_eq!(fs::read(&path).unwrap(), old);
  assert_eq!(dir.names(), ["a.daidalos"]);
}

#[test]
fn a_missing_folder_is_an_error() {
  let dir = TempDir::new();
  let result = write_project(&dir.file("nope/a.daidalos"), &small_project());
  assert!(matches!(result, Err(ProjectError::Io { .. })));
}

#[test]
fn a_very_long_file_name_works() {
  let dir = TempDir::new();
  let name = format!("{}.daidalos", "n".repeat(240));
  let path = dir.file(&name);
  write_project(&path, &small_project()).unwrap();
  write_project(&path, &small_project()).unwrap();
  assert_eq!(dir.names(), [name]);
}

#[test]
fn a_file_name_that_is_not_utf8_works() {
  let dir = TempDir::new();
  let path = dir.path().join(OsStr::from_bytes(b"caf\xE9\xFF.daidalos"));
  write_project(&path, &small_project()).unwrap();
  assert_eq!(read_project(&path).unwrap(), small_project());
  assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn the_permissions_of_an_existing_file_are_kept() {
  let dir = TempDir::new();
  let path = dir.file("private.daidalos");
  write_project(&path, &small_project()).unwrap();
  fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
  write_project(&path, &Project::new(Document::new())).unwrap();
  assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_new_file_is_not_executable_and_not_wider_than_0644() {
  let dir = TempDir::new();
  let path = dir.file("new.daidalos");
  write_project(&path, &small_project()).unwrap();
  let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
  assert_eq!(mode & !0o644, 0, "{mode:o}");
  assert_eq!(mode & 0o600, 0o600, "{mode:o}");
}
