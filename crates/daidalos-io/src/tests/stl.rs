//! Tests of the STL reader and writer.

use daidalos_model::mesh::MeshData;

use super::support::{cube_mesh, sphere_mesh};
use crate::stl::{
  StlError, StlFormat, StlLimits, detect_format, read_stl, read_stl_with, stl_binary_bytes, write_stl_ascii,
  write_stl_ascii_parts, write_stl_binary, write_stl_binary_parts,
};

fn ascii_bytes(mesh: &MeshData) -> Vec<u8> {
  let mut bytes = Vec::new();
  write_stl_ascii(mesh, &mut bytes).unwrap();
  bytes
}

fn same_shape(a: &MeshData, b: &MeshData) {
  assert_eq!(a.triangle_count(), b.triangle_count());
  assert_eq!(a.vertex_count(), b.vertex_count());
  let (ma, mb) = (a.measure(), b.measure());
  assert_eq!(ma.bounds, mb.bounds);
  assert_eq!(ma.area, mb.area);
  assert_eq!(ma.signed_volume, mb.signed_volume);
  assert!(corners(a) == corners(b), "the triangles differ");
}

/// The corner positions of every triangle: welding renumbers vertices, so meshes are compared by their triangles.
pub fn corners(mesh: &MeshData) -> Vec<[[u32; 3]; 3]> {
  mesh
    .indices()
    .as_chunks::<3>()
    .0
    .iter()
    .map(|triangle| [0, 1, 2].map(|at| mesh.positions()[triangle[at] as usize].map(|value| (value + 0.0).to_bits())))
    .collect()
}

fn binary_with(count: u32, triangles: usize) -> Vec<u8> {
  let mut bytes = vec![0_u8; 80];
  bytes.extend_from_slice(&count.to_le_bytes());
  bytes.extend(std::iter::repeat_n(0_u8, 50 * triangles));
  bytes
}

#[test]
fn a_cube_round_trips_through_binary() {
  let cube = cube_mesh(10.0, [1.0, 2.0, 3.0]);
  let bytes = stl_binary_bytes(&cube).unwrap();
  assert_eq!(bytes.len(), 84 + 50 * 12);
  assert_eq!(detect_format(&bytes).unwrap(), StlFormat::Binary);
  let back = read_stl(&bytes).unwrap();
  same_shape(&cube, &back);
  assert_eq!(back.vertex_count(), 8, "the corners are welded");
  assert!((back.measure().volume().unwrap() - 1000.0).abs() < 1e-6);
  assert!(back.topology().is_watertight());
}

#[test]
fn a_cube_round_trips_through_ascii() {
  let cube = cube_mesh(10.0, [1.0, 2.0, 3.0]);
  let bytes = ascii_bytes(&cube);
  assert_eq!(detect_format(&bytes).unwrap(), StlFormat::Ascii);
  same_shape(&cube, &read_stl(&bytes).unwrap());
}

#[test]
fn a_sphere_keeps_every_bit_in_both_formats() {
  let sphere = sphere_mesh(7.3);
  assert!(sphere.topology().is_watertight() && sphere.topology().is_oriented());
  let binary = read_stl(&stl_binary_bytes(&sphere).unwrap()).unwrap();
  let ascii = read_stl(&ascii_bytes(&sphere)).unwrap();
  same_shape(&sphere, &binary);
  same_shape(&sphere, &ascii);
  assert_eq!(binary.content_hash(), ascii.content_hash());
  assert_eq!(sphere.measure().volume(), binary.measure().volume());
}

#[test]
fn the_normals_follow_the_winding() {
  let cube = cube_mesh(2.0, [0.0; 3]);
  let bytes = stl_binary_bytes(&cube).unwrap();
  let normal = |triangle: usize| {
    let at = 84 + 50 * triangle;
    [0, 4, 8].map(|offset| f32::from_le_bytes(bytes[at + offset..at + offset + 4].try_into().unwrap()))
  };
  assert_eq!(normal(0), [0.0, 0.0, -1.0]);
  assert_eq!(normal(2), [0.0, 0.0, 1.0]);
  assert_eq!(normal(10), [1.0, 0.0, 0.0]);
}

#[test]
fn output_is_deterministic_and_the_header_is_not_solid() {
  let sphere = sphere_mesh(5.0);
  assert_eq!(stl_binary_bytes(&sphere).unwrap(), stl_binary_bytes(&sphere).unwrap());
  assert_eq!(ascii_bytes(&sphere), ascii_bytes(&sphere));
  let bytes = stl_binary_bytes(&sphere).unwrap();
  assert!(bytes.starts_with(b"Daidalos"));
  assert!(
    bytes[..80]
      .iter()
      .all(|&byte| byte == 0 || byte.is_ascii_graphic() || byte == b' ')
  );
}

#[test]
fn a_binary_file_that_starts_with_solid_is_binary() {
  let mut bytes = stl_binary_bytes(&cube_mesh(1.0, [0.0; 3])).unwrap();
  bytes[..5].copy_from_slice(b"solid");
  assert_eq!(detect_format(&bytes).unwrap(), StlFormat::Binary);
  assert_eq!(read_stl(&bytes).unwrap().triangle_count(), 12);
  let named = b"solid exported by some program                                                  ";
  bytes[..80].copy_from_slice(&named[..80]);
  assert_eq!(read_stl(&bytes).unwrap().triangle_count(), 12);
}

#[test]
fn ascii_is_lenient_about_case_white_space_names_and_normals() {
  let text = "\u{feff}SOLID  my part\r\n facet normal nan nan nan\r\n outer loop\r\n vertex 0 0 0\r\n  vertex 1e0 0 0 vertex 0 1 0\r\n endloop\r\n endfacet\r\nENDSOLID my part\r\n";
  let mesh = read_stl(text.as_bytes()).unwrap();
  assert_eq!((mesh.triangle_count(), mesh.vertex_count()), (1, 3));
  let two = format!(
    "{text}solid second\nfacet normal 0 0 1 outer loop vertex 0 0 5 vertex 1 0 5 vertex 0 1 5 endloop endfacet\nendsolid\n"
  );
  assert_eq!(read_stl(two.as_bytes()).unwrap().triangle_count(), 2);
}

#[test]
fn negative_zero_welds_with_zero() {
  let text = "solid z\nfacet normal 0 0 1\nouter loop\nvertex -0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\n\
              facet normal 0 0 1\nouter loop\nvertex 0 -0 0\nvertex 1 1 0\nvertex 1 0 0\nendloop\nendfacet\nendsolid z\n";
  assert_eq!(read_stl(text.as_bytes()).unwrap().vertex_count(), 4);
}

#[test]
fn degenerate_triangles_are_kept_and_counted() {
  let text = "solid d\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 2 0 0\nendloop\nendfacet\n\
              facet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid d\n";
  let mesh = read_stl(text.as_bytes()).unwrap();
  assert_eq!((mesh.triangle_count(), mesh.degenerate_triangles()), (2, 1));
  let mut binary = binary_with(2, 2);
  binary[84 + 12..84 + 24].copy_from_slice(&[0_u8; 12]);
  assert_eq!(read_stl(&binary).unwrap().degenerate_triangles(), 2);
}

#[test]
fn a_binary_file_cut_at_any_length_is_an_error_not_a_panic() {
  let bytes = stl_binary_bytes(&cube_mesh(1.0, [0.0; 3])).unwrap();
  for length in 0..bytes.len() {
    assert!(read_stl(&bytes[..length]).is_err(), "length {length}");
  }
  assert!(read_stl(&bytes).is_ok());
  let mut longer = bytes.clone();
  longer.push(0);
  assert!(matches!(read_stl(&longer), Err(StlError::LengthMismatch { .. })));
}

#[test]
fn an_ascii_file_cut_at_any_length_is_an_error_not_a_panic() {
  let bytes = ascii_bytes(&cube_mesh(1.0, [0.5; 3]));
  let last = bytes.iter().rposition(|&byte| !byte.is_ascii_whitespace()).unwrap();
  for length in 0..=last {
    // Only a cut inside the final name word still reads as a complete file.
    let result = read_stl(&bytes[..length]);
    if length < last - "Daidalos".len() {
      assert!(result.is_err(), "length {length}");
    }
  }
  assert!(read_stl(&bytes).is_ok());
}

#[test]
fn an_announced_count_is_checked_before_anything_is_allocated() {
  for count in [u32::MAX, 4_000_000_000, 5_000_001, 1] {
    let error = read_stl(&binary_with(count, 0)).unwrap_err();
    assert!(
      matches!(
        error,
        StlError::TooManyTriangles { .. } | StlError::LengthMismatch { .. }
      ),
      "{count}: {error}"
    );
  }
  let error = read_stl(&binary_with(u32::MAX, 0)).unwrap_err();
  assert!(error.to_string().contains("4294967295"), "{error}");
  assert!(matches!(
    read_stl_with(
      &binary_with(3, 3),
      &StlLimits {
        max_triangles: 2,
        ..StlLimits::default()
      }
    ),
    Err(StlError::TooManyTriangles { .. })
  ));
}

#[test]
fn big_files_are_refused_by_size() {
  let limits = StlLimits {
    max_file_bytes: 100,
    ..StlLimits::default()
  };
  assert!(matches!(
    read_stl_with(&binary_with(2, 2), &limits),
    Err(StlError::FileTooLarge { .. })
  ));
}

#[test]
fn nan_infinity_and_huge_numbers_are_refused() {
  let mut bytes = stl_binary_bytes(&cube_mesh(1.0, [0.0; 3])).unwrap();
  for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 2e9, -1.5e30] {
    let mut copy = bytes.clone();
    copy[84 + 12..84 + 16].copy_from_slice(&bad.to_le_bytes());
    let error = read_stl(&copy).unwrap_err();
    assert!(matches!(error, StlError::BadCoordinate(_)), "{bad}: {error}");
    assert!(error.to_string().contains("triangle 1"), "{error}");
  }
  bytes[84 + 12..84 + 16].copy_from_slice(&1e9_f32.to_le_bytes());
  assert!(read_stl(&bytes).is_ok());
  for bad in ["nan", "inf", "-infinity", "1e999", "3e9", "0x10", "1,5", "--1"] {
    let text = format!(
      "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex {bad} 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x\n"
    );
    let error = read_stl(text.as_bytes()).unwrap_err();
    assert!(
      matches!(&error, StlError::Malformed { line: 5, column: 8, .. }),
      "{bad}: {error:?}"
    );
  }
}

#[test]
fn malformed_ascii_reports_the_position() {
  let text = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0\nendloop\n";
  let error = read_stl(text.as_bytes()).unwrap_err();
  assert!(
    matches!(&error, StlError::Malformed { line: 6, column: 1, .. }),
    "{error:?}"
  );
  let text = "solid x\nfacet normal 0 0 1\nouter lop\n";
  let error = read_stl(text.as_bytes()).unwrap_err();
  assert!(
    matches!(&error, StlError::Malformed { line: 3, column: 7, .. }),
    "{error:?}"
  );
  assert!(error.to_string().starts_with("line 3, column 7"));
  let error = read_stl(b"solid x\nendsolid x\nhello\n").unwrap_err();
  assert!(
    matches!(&error, StlError::Malformed { line: 3, column: 1, .. }),
    "{error:?}"
  );
  assert!(
    matches!(read_stl(b"solid x\nendsolid x\n"), Err(StlError::Mesh(_))),
    "an empty solid"
  );
}

#[test]
fn ascii_limits_hold() {
  let long = "9".repeat(10_000);
  let text = format!("solid x\nfacet normal 0 0 1\nouter loop\nvertex {long} 0 0\n");
  assert!(matches!(read_stl(text.as_bytes()), Err(StlError::Malformed { .. })));
  let name = format!("solid {}\nendsolid\n", "n".repeat(100_000));
  assert!(matches!(read_stl(name.as_bytes()), Err(StlError::Malformed { .. })));
  let facets = "facet normal 0 0 1 outer loop vertex 0 0 0 vertex 1 0 0 vertex 0 1 0 endloop endfacet\n".repeat(5);
  let limits = StlLimits {
    max_triangles: 4,
    ..StlLimits::default()
  };
  let error = read_stl_with(format!("solid x\n{facets}endsolid\n").as_bytes(), &limits).unwrap_err();
  assert!(matches!(error, StlError::TooManyTriangles { .. }), "{error}");
}

#[test]
fn garbage_is_refused_without_a_panic() {
  assert!(matches!(read_stl(b""), Err(StlError::Empty)));
  assert!(matches!(read_stl(b"hello"), Err(StlError::NotStl(_))));
  assert!(read_stl(&[0xFF; 84]).is_err());
  assert!(read_stl(&[0_u8; 1000]).is_err());
  assert!(read_stl(b"solid\0\0\0").is_err());
  let mut state = 0x1234_5678_u32;
  let mut noise = |length: usize| -> Vec<u8> {
    (0..length)
      .map(|_| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
      })
      .collect()
  };
  for length in [1, 5, 83, 84, 85, 134, 500, 5000] {
    let mut bytes = noise(length);
    assert!(read_stl(&bytes).is_err() || bytes.len() >= 84);
    if bytes.len() >= 5 {
      bytes[..5].copy_from_slice(b"solid");
      assert!(read_stl(&bytes).is_err());
    }
  }
}

#[test]
fn parts_are_written_as_one_file_and_limits_refuse() {
  let (a, b) = (cube_mesh(1.0, [0.0; 3]), cube_mesh(2.0, [5.0, 0.0, 0.0]));
  let mut bytes = Vec::new();
  write_stl_binary_parts(&[&a, &b], &mut bytes, &StlLimits::default()).unwrap();
  let back = read_stl(&bytes).unwrap();
  assert_eq!(back.triangle_count(), 24);
  assert!((back.measure().volume().unwrap() - 9.0).abs() < 1e-9);
  let mut text = Vec::new();
  write_stl_ascii_parts(&[&a, &b], &mut text, &StlLimits::default()).unwrap();
  assert!(corners(&read_stl(&text).unwrap()) == corners(&back));
  let tight = StlLimits {
    max_triangles: 23,
    ..StlLimits::default()
  };
  assert!(matches!(
    write_stl_binary_parts(&[&a, &b], &mut Vec::new(), &tight),
    Err(StlError::TooManyTriangles { .. })
  ));
  assert!(matches!(
    write_stl_ascii_parts(&[&a, &b], &mut Vec::new(), &tight),
    Err(StlError::TooManyTriangles { .. })
  ));
  assert!(matches!(
    write_stl_binary_parts(&[], &mut Vec::new(), &StlLimits::default()),
    Err(StlError::NothingToWrite)
  ));
}

struct Failing(usize);

impl std::io::Write for Failing {
  fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
    if self.0 < bytes.len() {
      return Err(std::io::Error::other("disk full"));
    }
    self.0 -= bytes.len();
    Ok(bytes.len())
  }

  fn flush(&mut self) -> std::io::Result<()> {
    Ok(())
  }
}

#[test]
fn a_failing_destination_is_an_error() {
  let cube = cube_mesh(1.0, [0.0; 3]);
  assert!(matches!(
    write_stl_binary(&cube, &mut Failing(100)),
    Err(StlError::Io(_))
  ));
  assert!(matches!(
    write_stl_ascii(&cube, &mut Failing(100)),
    Err(StlError::Io(_))
  ));
}
