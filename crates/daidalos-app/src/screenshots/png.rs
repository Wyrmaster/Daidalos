//! A small PNG encoder for the screenshots: 8-bit RGB, an adaptive filter per row and the best deflate level of `flate2`.
//! GTK's own PNG writer keeps an alpha channel and uses a quick setting, so its files are about twice as big; the manual's
//! images have to stay within 150 KB each (AC-11.15). The output is the same for the same pixels, so the committed images
//! only change when the application looks different.

use flate2::Compression;
use flate2::write::ZlibEncoder;
use gtk::prelude::TextureExt;
use std::io::Write;

const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

fn crc_table() -> [u32; 256] {
  let mut table = [0_u32; 256];
  for (index, entry) in table.iter_mut().enumerate() {
    let mut value = index as u32;
    for _ in 0..8 {
      value = if value & 1 == 1 {
        0xEDB8_8320 ^ (value >> 1)
      } else {
        value >> 1
      };
    }
    *entry = value;
  }
  table
}

/// The CRC-32 of a PNG chunk (type and data).
fn crc32(parts: &[&[u8]]) -> u32 {
  let table = crc_table();
  let mut crc = u32::MAX;
  for byte in parts.iter().flat_map(|part| part.iter()) {
    crc = table[usize::from((crc as u8) ^ byte)] ^ (crc >> 8);
  }
  !crc
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
  png.extend_from_slice(&(data.len() as u32).to_be_bytes());
  png.extend_from_slice(kind);
  png.extend_from_slice(data);
  png.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

fn paeth(left: u8, above: u8, upper_left: u8) -> u8 {
  let (a, b, c) = (i16::from(left), i16::from(above), i16::from(upper_left));
  let estimate = a + b - c;
  let (da, db, dc) = ((estimate - a).abs(), (estimate - b).abs(), (estimate - c).abs());
  if da <= db && da <= dc {
    left
  } else if db <= dc {
    above
  } else {
    upper_left
  }
}

/// One row filtered with filter type `kind` (0 none, 1 sub, 2 up, 3 average, 4 Paeth); `bpp` is bytes per pixel.
fn filter_row(kind: u8, row: &[u8], above: &[u8], bpp: usize) -> Vec<u8> {
  let mut out = Vec::with_capacity(row.len() + 1);
  out.push(kind);
  for (index, &value) in row.iter().enumerate() {
    let left = if index >= bpp { row[index - bpp] } else { 0 };
    let up = above[index];
    let upper_left = if index >= bpp { above[index - bpp] } else { 0 };
    out.push(match kind {
      0 => value,
      1 => value.wrapping_sub(left),
      2 => value.wrapping_sub(up),
      3 => value.wrapping_sub(((u16::from(left) + u16::from(up)) / 2) as u8),
      _ => value.wrapping_sub(paeth(left, up, upper_left)),
    });
  }
  out
}

/// The filtered row whose bytes, read as signed numbers, add up to the least (the usual heuristic).
fn best_row(row: &[u8], above: &[u8], bpp: usize) -> Vec<u8> {
  (0..=4)
    .map(|kind| filter_row(kind, row, above, bpp))
    .min_by_key(|filtered| {
      filtered[1..]
        .iter()
        .map(|byte| u64::from((*byte as i8).unsigned_abs()))
        .sum::<u64>()
    })
    .unwrap_or_default()
}

/// Encodes `rgb` (three bytes per pixel, `width` x `height`) as a PNG file.
pub fn encode_rgb(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, String> {
  let stride = width as usize * 3;
  if rgb.len() != stride * height as usize {
    return Err("the pixel data does not fit the size".to_string());
  }
  let zero = vec![0_u8; stride];
  let mut raw = Vec::with_capacity((stride + 1) * height as usize);
  for (index, row) in rgb.chunks(stride).enumerate() {
    let above = if index == 0 {
      &zero[..]
    } else {
      &rgb[(index - 1) * stride..index * stride]
    };
    raw.extend(best_row(row, above, 3));
  }
  let mut deflater = ZlibEncoder::new(Vec::new(), Compression::best());
  deflater.write_all(&raw).map_err(|error| error.to_string())?;
  let compressed = deflater.finish().map_err(|error| error.to_string())?;
  let mut header = Vec::new();
  header.extend_from_slice(&width.to_be_bytes());
  header.extend_from_slice(&height.to_be_bytes());
  header.extend_from_slice(&[8, 2, 0, 0, 0]);
  let mut png = SIGNATURE.to_vec();
  chunk(&mut png, b"IHDR", &header);
  chunk(&mut png, b"IDAT", &compressed);
  chunk(&mut png, b"IEND", &[]);
  Ok(png)
}

/// The texture as an opaque PNG: the pixels are put on white (the corners of a window are see-through).
pub fn from_texture(texture: &gtk::gdk::Texture) -> Result<Vec<u8>, String> {
  let (width, height) = (texture.width(), texture.height());
  let mut downloader = gtk::gdk::TextureDownloader::new(texture);
  downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
  let (bytes, stride) = downloader.download_bytes();
  let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
  for row in bytes.chunks(stride).take(height as usize) {
    for pixel in row.as_chunks::<4>().0.iter().take(width as usize) {
      let alpha = u16::from(pixel[3]);
      rgb.extend(
        pixel[..3]
          .iter()
          .map(|value| ((u16::from(*value) * alpha + 255 * (255 - alpha)) / 255) as u8),
      );
    }
  }
  encode_rgb(width as u32, height as u32, &rgb)
}

#[cfg(test)]
mod tests {
  use super::*;
  use flate2::read::ZlibDecoder;
  use std::io::Read;

  /// Reads the pixels back from a PNG made by [`encode_rgb`] (all filter types).
  fn decode(png: &[u8]) -> (u32, u32, Vec<u8>) {
    assert_eq!(&png[..8], &SIGNATURE);
    let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
    let length = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
    assert_eq!(&png[37..41], b"IDAT");
    let mut raw = Vec::new();
    ZlibDecoder::new(&png[41..41 + length]).read_to_end(&mut raw).unwrap();
    let stride = width as usize * 3;
    let mut pixels: Vec<u8> = Vec::new();
    for row in raw.chunks(stride + 1) {
      let above: Vec<u8> = pixels
        .len()
        .checked_sub(stride)
        .map_or(vec![0; stride], |at| pixels[at..].to_vec());
      let mut line = vec![0_u8; stride];
      for index in 0..stride {
        let left = if index >= 3 { line[index - 3] } else { 0 };
        let upper_left = if index >= 3 { above[index - 3] } else { 0 };
        let predicted = match row[0] {
          0 => 0,
          1 => left,
          2 => above[index],
          3 => ((u16::from(left) + u16::from(above[index])) / 2) as u8,
          _ => paeth(left, above[index], upper_left),
        };
        line[index] = row[1 + index].wrapping_add(predicted);
      }
      pixels.extend(line);
    }
    (width, height, pixels)
  }

  fn picture(width: u32, height: u32) -> Vec<u8> {
    (0..width * height * 3)
      .map(|index| ((index * 7 + (index / 3) * (index / 11)) % 251) as u8)
      .collect()
  }

  #[test]
  fn the_pixels_survive_the_round_trip() {
    let pixels = picture(37, 19);
    let png = encode_rgb(37, 19, &pixels).unwrap();
    assert_eq!(decode(&png), (37, 19, pixels));
  }

  #[test]
  fn the_same_pixels_give_the_same_file_and_flat_areas_are_small() {
    let flat = vec![200_u8; 300 * 200 * 3];
    let first = encode_rgb(300, 200, &flat).unwrap();
    assert_eq!(first, encode_rgb(300, 200, &flat).unwrap());
    assert!(first.len() < 1000, "{}", first.len());
  }

  #[test]
  fn the_crc_of_the_empty_end_chunk_is_the_known_value() {
    assert_eq!(crc32(&[b"IEND"]), 0xAE42_6082);
  }

  #[test]
  fn data_that_does_not_fit_the_size_is_refused() {
    assert!(encode_rgb(2, 2, &[0; 11]).is_err());
  }
}
