//! Hostile, damaged and absurd files: every one is an error, none a panic or an out-of-memory.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::support::{document_json, patched, small_bytes, zip_with};
use crate::project::{Limits, ProjectError, ProjectReader, read_project, read_project_bytes};

fn read(bytes: &[u8]) -> Result<crate::project::Project, ProjectError> {
  read_project_bytes(bytes)
}

fn with_limits(limits: Limits) -> ProjectReader {
  ProjectReader {
    limits,
    ..ProjectReader::default()
  }
}

/// A valid document plus extra entries.
fn archive(extra: &[(&str, &[u8])]) -> Vec<u8> {
  let json = document_json();
  let mut entries: Vec<(&str, &[u8])> = vec![("project.json", json.as_bytes())];
  entries.extend_from_slice(extra);
  zip_with(&entries)
}

/// A small deterministic pseudo-random generator.
struct Noise(u64);

impl Noise {
  fn next(&mut self) -> u8 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    (self.0 >> 24) as u8
  }

  fn bytes(&mut self, length: usize) -> Vec<u8> {
    (0..length).map(|_| self.next()).collect()
  }
}

#[test]
fn the_unmodified_small_file_reads() {
  assert!(read(&small_bytes()).is_ok());
}

#[test]
fn an_empty_file_is_not_a_project() {
  assert!(matches!(read(&[]), Err(ProjectError::NotAProject(_))));
  let dir = super::support::TempDir::new();
  std::fs::write(dir.file("empty.daidalos"), b"").unwrap();
  assert!(matches!(
    read_project(&dir.file("empty.daidalos")),
    Err(ProjectError::NotAProject(_))
  ));
}

#[test]
fn a_missing_file_is_an_io_error() {
  let dir = super::support::TempDir::new();
  assert!(matches!(
    read_project(&dir.file("nothing")),
    Err(ProjectError::Io { .. })
  ));
}

#[test]
fn a_file_that_is_a_folder_is_an_error() {
  let dir = super::support::TempDir::new();
  assert!(read_project(dir.path()).is_err());
}

#[test]
fn a_file_cut_at_any_length_is_an_error() {
  let bytes = small_bytes();
  assert!(
    bytes.len() < 4000,
    "the file is small enough for the loop: {}",
    bytes.len()
  );
  for length in 0..bytes.len() {
    assert!(read(&bytes[..length]).is_err(), "cut at {length} of {}", bytes.len());
  }
}

#[test]
fn a_flipped_byte_never_panics() {
  let bytes = small_bytes();
  for at in 0..bytes.len() {
    for mask in [0x01, 0x80, 0xFF] {
      let mut damaged = bytes.clone();
      damaged[at] ^= mask;
      // Either the damage is harmless (an unused field) or it is an error; what matters is that it returns.
      let _ = read(&damaged);
    }
  }
}

#[test]
fn flipped_bytes_in_the_content_are_caught() {
  let bytes = small_bytes();
  // The thumbnail is stored; the bytes of its content follow its local header (30 + name length).
  let at = bytes
    .windows(8)
    .position(|window| window == b"\x89PNG\r\n\x1a\n")
    .unwrap();
  let mut damaged = bytes.clone();
  damaged[at + 9] ^= 0xFF;
  assert!(matches!(read(&damaged), Err(ProjectError::Corrupt(_))));
}

#[test]
fn random_garbage_is_not_a_project() {
  let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
  for length in [1, 2, 3, 21, 22, 23, 100, 1000, 70_000] {
    for _ in 0..8 {
      assert!(read(&noise.bytes(length)).is_err(), "length {length}");
    }
  }
}

#[test]
fn garbage_behind_a_zip_signature_or_with_an_end_record_is_an_error() {
  let mut noise = Noise(42);
  for length in [10, 200, 5000] {
    let mut bytes = b"PK\x03\x04".to_vec();
    bytes.extend(noise.bytes(length));
    assert!(read(&bytes).is_err());
    bytes.extend_from_slice(b"PK\x05\x06");
    bytes.extend(noise.bytes(18));
    let _ = read(&bytes);
  }
}

#[test]
fn bytes_behind_the_end_record_are_refused() {
  let mut bytes = small_bytes();
  bytes.extend_from_slice(b"trailing junk");
  assert!(matches!(read(&bytes), Err(ProjectError::NotAProject(_))));
}

#[test]
fn a_zip_without_a_document_is_not_a_project() {
  let bytes = zip_with(&[("imports/part.stl", b"x")]);
  assert!(matches!(read(&bytes), Err(ProjectError::NotAProject(_))));
  assert!(matches!(read(&zip_with(&[])), Err(ProjectError::NotAProject(_))));
}

#[test]
fn a_zip_bomb_is_refused_by_its_ratio() {
  let zeros = vec![0_u8; 20 * 1024 * 1024];
  let bytes = archive(&[("imports/bomb.bin", &zeros)]);
  assert!(bytes.len() < 200_000, "the bomb is small: {}", bytes.len());
  let error = read(&bytes).unwrap_err();
  assert!(
    matches!(&error, ProjectError::Limit(text) if text.contains("zip bomb")),
    "{error}"
  );
}

#[test]
fn a_big_json_is_refused_by_the_model_limit() {
  let blanks = vec![b' '; daidalos_model::document::MAX_JSON_BYTES + 1];
  let bytes = zip_with(&[("project.json", &blanks)]);
  assert!(matches!(read(&bytes), Err(ProjectError::Limit(_))));
}

#[test]
fn an_oversized_entry_is_refused_by_its_declared_size() {
  let limits = Limits {
    max_entry_bytes: 100,
    ..Limits::default()
  };
  let bytes = archive(&[("imports/big.bin", &[1_u8; 200])]);
  assert!(matches!(
    with_limits(limits).read_bytes(&bytes),
    Err(ProjectError::Limit(_))
  ));
  let limits = Limits {
    max_thumbnail_bytes: 10,
    ..Limits::default()
  };
  let bytes = archive(&[("thumbnail.png", &[1_u8; 200])]);
  assert!(matches!(
    with_limits(limits).read_bytes(&bytes),
    Err(ProjectError::Limit(_))
  ));
}

#[test]
fn many_entries_just_under_the_ratio_exemption_are_a_bomb_together() {
  let zeros = vec![0_u8; 1024 * 1024];
  let names: Vec<String> = (0..50).map(|index| format!("imports/z{index}.bin")).collect();
  let json = document_json();
  let mut entries: Vec<(&str, &[u8])> = vec![("project.json", json.as_bytes())];
  entries.extend(names.iter().map(|name| (name.as_str(), zeros.as_slice())));
  let error = read(&zip_with(&entries)).unwrap_err();
  assert!(
    matches!(&error, ProjectError::Limit(text) if text.contains("together")),
    "{error}"
  );
}

#[test]
fn the_total_size_is_limited() {
  let limits = Limits {
    max_total_bytes: 100_000,
    ..Limits::default()
  };
  let a = [1_u8; 60_000];
  let bytes = archive(&[("imports/a.bin", &a), ("imports/b.bin", &a)]);
  assert!(matches!(
    with_limits(limits).read_bytes(&bytes),
    Err(ProjectError::Limit(_))
  ));
}

#[test]
fn the_file_size_is_limited() {
  let limits = Limits {
    max_file_bytes: 100,
    ..Limits::default()
  };
  assert!(matches!(
    with_limits(limits).read_bytes(&small_bytes()),
    Err(ProjectError::Limit(_))
  ));
}

#[test]
fn a_document_over_a_small_json_limit_is_refused() {
  let limits = Limits {
    max_json_bytes: 50,
    ..Limits::default()
  };
  assert!(matches!(
    with_limits(limits).read_bytes(&small_bytes()),
    Err(ProjectError::Limit(_))
  ));
}

#[test]
fn too_many_entries_are_refused() {
  let names: Vec<String> = (0..5000).map(|index| format!("imports/f{index}.bin")).collect();
  let mut entries: Vec<(&str, &[u8])> = Vec::new();
  let json = document_json();
  entries.push(("project.json", json.as_bytes()));
  entries.extend(names.iter().map(|name| (name.as_str(), &b"x"[..])));
  let error = read(&zip_with(&entries)).unwrap_err();
  assert!(
    matches!(&error, ProjectError::Limit(text) if text.contains("entries")),
    "{error}"
  );
}

#[test]
fn a_claimed_huge_entry_count_is_refused_before_the_directory_is_read() {
  let mut bytes = small_bytes();
  let end = end_record(&bytes);
  assert_eq!(&bytes[end..end + 4], b"PK\x05\x06");
  for field in [8, 10] {
    bytes[end + field] = 0xFF;
    bytes[end + field + 1] = 0xFF;
  }
  assert!(matches!(read(&bytes), Err(ProjectError::Limit(_))));
}

fn end_record(bytes: &[u8]) -> usize {
  bytes.windows(4).rposition(|window| window == b"PK\x05\x06").unwrap()
}

#[test]
fn zip64_archives_are_refused() {
  let bytes = small_bytes();
  let end = end_record(&bytes);
  let mut locator = b"PK\x06\x07".to_vec();
  locator.extend_from_slice(&[0; 16]);
  let mut hostile = bytes[..end].to_vec();
  hostile.extend(locator);
  hostile.extend_from_slice(&bytes[end..]);
  assert!(matches!(read(&hostile), Err(ProjectError::Limit(_))));
}

fn placeholder(length: usize) -> String {
  "z".repeat(length)
}

fn renamed(name: &str) -> Result<crate::project::Project, ProjectError> {
  let stand_in = placeholder(name.len());
  let bytes = archive(&[(&stand_in, b"content")]);
  read(&patched(&bytes, &stand_in, name))
}

#[test]
fn unsafe_names_are_refused() {
  let names = [
    "../evil.txt",
    "/etc/passwd",
    "imports/../../x",
    "imports/../x.bin",
    "imports//x.bin",
    "imports/./x.bin",
    "a/../b.bin",
    "..",
    "imports\\x.bin",
    "..\\evil.txt",
    "C:evil.bin",
    "imports/x.bin:s",
    "imports/a b.bin",
    "imports/.hidden",
    "imports/a\u{0}b.bin",
    "imports/a\u{1}b.bin",
    "imports/\u{e9}.stl",
    "imports/evil\u{202e}fdp.stl",
    "imports/x/y.bin",
    "folder/",
  ];
  for name in names {
    let error = renamed(name).unwrap_err();
    assert!(matches!(error, ProjectError::UnsafeEntry(_)), "{name:?} gave {error}");
  }
}

#[test]
fn a_hostile_name_is_shown_escaped_and_short() {
  let name = "imports/\u{202e}\u{0}".to_string() + &"x".repeat(100);
  let error = renamed(&name).unwrap_err().to_string();
  assert!(!error.contains('\u{202e}') && !error.contains('\0'), "{error}");
  assert!(error.len() < 200, "{error}");
}

#[test]
fn an_unknown_entry_is_refused() {
  let error = read(&archive(&[("notes.txt", b"hi")])).unwrap_err();
  assert!(matches!(error, ProjectError::UnknownEntry(_)), "{error}");
  assert!(matches!(
    read(&archive(&[("meta/extra.json", b"{}")])),
    Err(ProjectError::UnknownEntry(_))
  ));
}

#[test]
fn duplicate_names_are_refused() {
  let bytes = archive(&[("imports/aaaa.stl", b"1"), ("imports/bbbb.stl", b"2")]);
  let error = read(&patched(&bytes, "bbbb", "aaaa")).unwrap_err();
  assert!(
    matches!(&error, ProjectError::Corrupt(text) if text.contains("twice")),
    "{error}"
  );
  let bytes = archive(&[("imports/aaaa.stl", b"1"), ("imports/AAAA.stl", b"2")]);
  let error = read(&bytes).unwrap_err();
  assert!(
    matches!(&error, ProjectError::UnsafeEntry(text) if text.contains("used twice")),
    "{error}"
  );
  let bytes = zip_with(&[("project.json", b"{}"), ("projecx.json", b"{}")]);
  let error = read(&patched(&bytes, "projecx", "project")).unwrap_err();
  assert!(
    matches!(&error, ProjectError::Corrupt(text) if text.contains("twice")),
    "{error}"
  );
}

#[test]
fn symbolic_links_are_refused() {
  let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
  let options = SimpleFileOptions::default();
  zip.start_file("project.json", options).unwrap();
  zip.write_all(document_json().as_bytes()).unwrap();
  zip.add_symlink("imports/link.stl", "/etc/passwd", options).unwrap();
  let bytes = zip.finish().unwrap().into_inner();
  let error = read(&bytes).unwrap_err();
  assert!(
    matches!(&error, ProjectError::UnsafeEntry(text) if text.contains("symbolic link")),
    "{error}"
  );
}

#[test]
fn encrypted_entries_are_refused() {
  let mut bytes = archive(&[("imports/a.stl", b"x")]);
  let mut at = 0;
  while let Some(offset) = bytes[at..].windows(4).position(|window| window == b"PK\x01\x02") {
    bytes[at + offset + 8] |= 1;
    at += offset + 4;
  }
  let error = read(&bytes).unwrap_err();
  assert!(
    matches!(&error, ProjectError::UnsafeEntry(text) if text.contains("encrypted")),
    "{error}"
  );
}

#[test]
fn other_compression_methods_are_refused() {
  let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
  let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
  zip.start_file("project.json", options).unwrap();
  zip.write_all(document_json().as_bytes()).unwrap();
  let mut bytes = zip.finish().unwrap().into_inner();
  let at = bytes.windows(4).position(|window| window == b"PK\x01\x02").unwrap();
  bytes[at + 10] = 12; // bzip2
  let error = read(&bytes).unwrap_err();
  assert!(
    matches!(&error, ProjectError::UnsafeEntry(text) if text.contains("compression")),
    "{error}"
  );
}

#[test]
fn an_entry_that_lies_about_its_size_is_damaged() {
  let content = vec![5_u8; 5000];
  let mut bytes = archive(&[("imports/a.stl", &content)]);
  let central = bytes.windows(4).rposition(|window| window == b"PK\x01\x02").unwrap();
  // Declare 100 bytes in the central directory (offset 24) while the data holds 5000.
  bytes[central + 24..central + 28].copy_from_slice(&100_u32.to_le_bytes());
  assert!(matches!(read(&bytes), Err(ProjectError::Corrupt(_))));
}

#[test]
fn a_document_that_is_not_json_or_text_is_refused() {
  for content in [
    &b"not json"[..],
    b"",
    b"\xFF\xFE\x00",
    b"{\"format_version\": 1}",
    b"[]",
    b"null",
  ] {
    let error = read(&zip_with(&[("project.json", content)])).unwrap_err();
    assert!(
      matches!(error, ProjectError::Corrupt(_) | ProjectError::Document(_)),
      "{content:?}: {error}"
    );
  }
}

#[test]
fn a_deeply_nested_document_does_not_overflow_the_stack() {
  let deep = format!("{}{}", "[".repeat(200_000), "]".repeat(200_000));
  assert!(read(&zip_with(&[("project.json", deep.as_bytes())])).is_err());
  let objects = format!("{}1{}", "{\"a\":".repeat(100_000), "}".repeat(100_000));
  assert!(read(&zip_with(&[("project.json", objects.as_bytes())])).is_err());
}
