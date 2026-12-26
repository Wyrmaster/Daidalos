//! Writing 3MF: one object per part, unit millimeter unless another is asked for, nothing changed on the meshes.
//!
//! Layout: `[Content_Types].xml`, `_rels/.rels`, `3D/3dmodel.model`, in this order, with the time stamp 1980-01-01 and
//! one deflate level, so the same input gives the same bytes. The model XML is streamed into the zip (no second copy
//! of the mesh and no whole XML string in memory).

use std::io::{BufWriter, Cursor, Seek, Write};

use daidalos_model::mesh::{MAX_MESH_TRIANGLES, MeshData};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use super::error::ThreeMfError;
use super::limits::ThreeMfLimits;
use super::unit::ThreeMfUnit;

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\
</Types>";

const RELATIONSHIPS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" \
Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\
</Relationships>";

const MODEL_START: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"";
const MODEL_AFTER_UNIT: &str = "\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n\
<metadata name=\"Application\">Daidalos</metadata>\n<resources>\n";

const COMPRESSION_LEVEL: i64 = 6;
const FILE_MODE: u32 = 0o644;
const MAX_NAME_CHARS: usize = 100;

/// One mesh of the file, written as one object (and one build item).
#[derive(Debug, Clone, Copy)]
pub struct ThreeMfPart<'a> {
  /// The name of the object. Control characters are removed and long names cut at 100 characters; an empty name
  /// becomes `Part n`.
  pub name: &'a str,
  /// The triangles in mm, written as they are (not welded, flipped or repaired).
  pub mesh: &'a MeshData,
}

fn escape(text: &str) -> String {
  let mut escaped = String::with_capacity(text.len());
  for character in text.chars() {
    match character {
      '&' => escaped.push_str("&amp;"),
      '<' => escaped.push_str("&lt;"),
      '>' => escaped.push_str("&gt;"),
      '"' => escaped.push_str("&quot;"),
      '\'' => escaped.push_str("&apos;"),
      other => escaped.push(other),
    }
  }
  escaped
}

fn object_name(name: &str, number: usize) -> String {
  let cleaned: String = name
    .chars()
    .filter(|character| !character.is_control() && !matches!(character, '\u{fffe}' | '\u{ffff}'))
    .take(MAX_NAME_CHARS)
    .collect();
  if cleaned.trim().is_empty() {
    format!("Part {number}")
  } else {
    cleaned
  }
}

fn check_parts(parts: &[ThreeMfPart<'_>], limits: &ThreeMfLimits, unit: ThreeMfUnit) -> Result<(), ThreeMfError> {
  if parts.is_empty() {
    return Err(ThreeMfError::NothingToWrite);
  }
  if parts.len() > limits.max_items {
    return Err(ThreeMfError::Invalid(format!(
      "{} parts (at most {})",
      parts.len(),
      limits.max_items
    )));
  }
  let triangles: usize = parts.iter().map(|part| part.mesh.triangle_count()).sum();
  let vertices: usize = parts.iter().map(|part| part.mesh.vertex_count()).sum();
  if triangles > MAX_MESH_TRIANGLES || vertices > limits.max_vertices {
    return Err(ThreeMfError::Invalid(format!(
      "{triangles} triangles and {vertices} vertices are more than the limits ({} and {})",
      MAX_MESH_TRIANGLES, limits.max_vertices
    )));
  }
  check_model_size(parts, limits.max_model_bytes, unit)
}

/// Counts the bytes of a write without keeping them.
struct Counter(u64);

impl Write for Counter {
  fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
    self.0 += bytes.len() as u64;
    Ok(bytes.len())
  }

  fn flush(&mut self) -> std::io::Result<()> {
    Ok(())
  }
}

/// The reader refuses a model part above its limit, so the writer must not produce one (the size is counted exactly by
/// formatting once into a counter).
fn check_model_size(parts: &[ThreeMfPart<'_>], max: u64, unit: ThreeMfUnit) -> Result<(), ThreeMfError> {
  let mut counter = Counter(0);
  write_model(&mut counter, parts, unit)?;
  if counter.0 > max {
    return Err(ThreeMfError::Invalid(format!(
      "the model part would be {} bytes, more than the limit of {max} that the reader accepts",
      counter.0
    )));
  }
  Ok(())
}

fn write_object(out: &mut impl Write, id: usize, name: &str, mesh: &MeshData) -> std::io::Result<()> {
  writeln!(
    out,
    "<object id=\"{id}\" name=\"{}\" type=\"model\"><mesh><vertices>",
    escape(name)
  )?;
  for [x, y, z] in mesh.positions() {
    writeln!(out, "<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>")?;
  }
  writeln!(out, "</vertices><triangles>")?;
  for triangle in mesh.indices().as_chunks::<3>().0 {
    writeln!(
      out,
      "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
      triangle[0], triangle[1], triangle[2]
    )?;
  }
  writeln!(out, "</triangles></mesh></object>")
}

fn write_model(out: &mut impl Write, parts: &[ThreeMfPart<'_>], unit: ThreeMfUnit) -> std::io::Result<()> {
  out.write_all(MODEL_START.as_bytes())?;
  out.write_all(unit.name().as_bytes())?;
  out.write_all(MODEL_AFTER_UNIT.as_bytes())?;
  for (at, part) in parts.iter().enumerate() {
    write_object(out, at + 1, &object_name(part.name, at + 1), part.mesh)?;
  }
  writeln!(out, "</resources>\n<build>")?;
  for at in 0..parts.len() {
    writeln!(out, "<item objectid=\"{}\"/>", at + 1)?;
  }
  writeln!(out, "</build>\n</model>")
}

fn options() -> SimpleFileOptions {
  SimpleFileOptions::default()
    .compression_method(CompressionMethod::Deflated)
    .compression_level(Some(COMPRESSION_LEVEL))
    .last_modified_time(DateTime::default())
    .unix_permissions(FILE_MODE)
}

fn invalid(error: impl std::fmt::Display) -> ThreeMfError {
  ThreeMfError::Invalid(error.to_string())
}

/// Writes the parts as a 3MF file to `out` and returns it. The output is deterministic.
pub fn write_3mf<W: Write + Seek>(parts: &[ThreeMfPart<'_>], out: W) -> Result<W, ThreeMfError> {
  write_3mf_with(parts, out, &ThreeMfLimits::default())
}

/// Like [`write_3mf`] with other limits (the reader's model size limit is what the file must stay within).
pub fn write_3mf_with<W: Write + Seek>(
  parts: &[ThreeMfPart<'_>],
  out: W,
  limits: &ThreeMfLimits,
) -> Result<W, ThreeMfError> {
  write_3mf_in_unit(parts, out, limits, ThreeMfUnit::Millimeter)
}

/// Like [`write_3mf_with`], declaring `unit` in the file: the coordinates of the meshes are then numbers of that unit
/// (the caller scales them; nothing is converted here). The export pipeline uses it for its unit option.
pub fn write_3mf_in_unit<W: Write + Seek>(
  parts: &[ThreeMfPart<'_>],
  out: W,
  limits: &ThreeMfLimits,
  unit: ThreeMfUnit,
) -> Result<W, ThreeMfError> {
  check_parts(parts, limits, unit)?;
  let mut zip = ZipWriter::new(out);
  zip.start_file("[Content_Types].xml", options()).map_err(invalid)?;
  zip.write_all(CONTENT_TYPES.as_bytes())?;
  zip.start_file("_rels/.rels", options()).map_err(invalid)?;
  zip.write_all(RELATIONSHIPS.as_bytes())?;
  zip.start_file("3D/3dmodel.model", options()).map_err(invalid)?;
  let mut buffered = BufWriter::with_capacity(1 << 16, &mut zip);
  write_model(&mut buffered, parts, unit)?;
  buffered.flush()?;
  drop(buffered);
  zip.finish().map_err(invalid)
}

/// A 3MF file in memory.
pub fn write_3mf_bytes(parts: &[ThreeMfPart<'_>]) -> Result<Vec<u8>, ThreeMfError> {
  write_3mf(parts, Cursor::new(Vec::new())).map(Cursor::into_inner)
}
