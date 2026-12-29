//! The model side of the getting-started tutorial without a window (T-66, AC-11.7): a 40 x 20 mm rectangle extruded
//! 5 mm, the four top edges rounded with 2 mm, exported as binary STL and read back. The smoke part `tutorial` performs
//! the same steps through the window.

use std::f64::consts::PI;

use daidalos_io::export::{ExportFormat, ExportHooks, ExportOptions, export_to_bytes};
use daidalos_model::document::{OriginPlane, PlaneRef};
use daidalos_model::mesh::ExportGroup;

use super::dressup::{self, DressUpEditor};
use super::field::RefValue;
use super::session::FormMode;
use super::testkit::*;
use crate::smoke_tutorial::{
  EXTRUDE_TEXT, FILLET_TEXT, HEIGHT_TEXT, PLATE_SIZE, PLATE_VOLUME, WIDTH_TEXT, is_the_plate, stl_facts,
};

const XY: PlaneRef = PlaneRef::Origin { plane: OriginPlane::Xy };

#[test]
fn the_tutorial_plate_exports_as_a_closed_stl_of_the_stated_size() {
  let mut kit = Kit::new();
  let (_, step, body) = kit.block(XY, (0.0, 0.0), (40.0, 20.0), "5 mm", "Plate");
  let model = rebuilt(&kit.document);
  let edges: Vec<RefValue> = edges_where(&model, body, step, |hint| (hint.centroid[2] - 5.0).abs() < 1e-6);
  assert_eq!(edges.len(), 4);
  let form = real_form(DressUpEditor::fillet(), kit.shared(), FormMode::Create);
  form.set_refs(dressup::EDGES, edges);
  form.set_text(dressup::SIZE, "2 mm");
  let mut document = kit.document.clone();
  form.confirm().unwrap().run_on(&mut document).unwrap().unwrap();
  let model = rebuilt(&document);

  let group = ExportGroup::visible(model.document());
  let options = ExportOptions::new(ExportFormat::StlBinary);
  let (bytes, report) = export_to_bytes(&model, &group, &options, &mut ExportHooks::none()).unwrap();
  assert!(report.is_watertight());
  assert!(report.warnings().is_empty());
  let facts = stl_facts(&bytes).expect("a binary STL of the right length");
  assert!(is_the_plate(&facts), "{facts:?}");
  for (found, wanted) in facts.size.iter().zip(PLATE_SIZE) {
    assert!((found - wanted).abs() < 1e-3, "{found} != {wanted}");
  }
  // Four edges of 40, 20, 40 and 20 mm lose (1 - pi / 4) r^2 each; the corners count a little less than that sum.
  let removed = (1.0 - PI / 4.0) * 4.0 * 120.0;
  assert!((PLATE_VOLUME - facts.volume - removed).abs() < 3.0, "{}", facts.volume);
}

#[test]
fn the_stl_reader_rejects_a_wrong_length_and_an_open_mesh() {
  assert_eq!(stl_facts(&[0; 10]), None);
  let mut bytes = vec![0u8; 84 + 50];
  bytes[80] = 1;
  let open = stl_facts(&bytes).expect("one triangle");
  assert!(!open.closed);
  bytes.pop();
  assert_eq!(stl_facts(&bytes), None);
  let mut huge = vec![0u8; 84 + 50];
  huge[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
  assert_eq!(stl_facts(&huge), None);
  let mut nan = vec![0u8; 84 + 50];
  nan[80] = 1;
  nan[96..100].copy_from_slice(&f32::NAN.to_le_bytes());
  assert_eq!(stl_facts(&nan), None);
}

/// The page and the smoke part must quote the same numbers: a change on either side fails here.
#[test]
fn the_getting_started_page_quotes_the_numbers_the_smoke_part_types() {
  let page = include_str!("../../../../docs/manual/getting-started.md");
  for typed in [WIDTH_TEXT, HEIGHT_TEXT, EXTRUDE_TEXT, FILLET_TEXT] {
    assert!(
      page.contains(&format!("`{typed}`")),
      "the page does not quote `{typed}`"
    );
  }
  let size = PLATE_SIZE.map(|value| value.to_string()).join(" x ");
  assert!(page.contains(&size), "the page does not state the size {size}");
}
