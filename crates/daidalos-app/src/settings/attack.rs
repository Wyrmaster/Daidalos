//! Tester pass on the settings of FR-19, FR-22 and FR-12: a settings file written by hand or by another tool, with
//! values the schema does not allow. The store must give the defaults, never panic.

use std::cell::Cell;
use std::rc::Rc;

use gtk::gio;

use super::work_area::WorkAreaScheme;
use super::{LayoutStore, find_schema};

fn store_from(contents: &str, name: &str) -> (LayoutStore, std::path::PathBuf) {
  let directory = std::env::temp_dir().join(format!("daidalos-attack-{name}-{}", std::process::id()));
  std::fs::create_dir_all(&directory).unwrap();
  let file = directory.join("settings.ini");
  std::fs::write(&file, contents).unwrap();
  let schema = find_schema().expect("the schema is compiled by build.rs in a debug build");
  let backend = gio::keyfile_settings_backend_new(
    file.to_str().unwrap(),
    "/io/github/Wyrmaster/Daidalos/",
    Some("daidalos"),
  );
  (LayoutStore::on_backend(&schema, Some(&backend)), directory)
}

#[test]
fn hostile_values_in_the_settings_file_give_the_defaults() {
  let cases = [
    "[daidalos]\nauto-fit=banana\nwork-area-scheme=sepia\ngrid-precision=nan\n",
    "[daidalos]\nauto-fit=\nwork-area-scheme=\ngrid-precision=\n",
    "[daidalos]\nauto-fit=1\nwork-area-scheme=true\ngrid-precision=1e999\n",
    "[daidalos]\nauto-fit='yes'\nwork-area-scheme=\"dark\"\ngrid-precision=-5\n",
    "[daidalos]\nauto-fit=true\nwork-area-scheme='LIGHT'\ngrid-precision=0\n",
    "[daidalos]\nwork-area-scheme='light\\u0000'\nmanual-page='../../../etc/passwd'\n",
    "garbage without a group\n\u{0}\u{1}\u{2}",
  ];
  for (index, contents) in cases.iter().enumerate() {
    let (store, directory) = store_from(contents, &format!("hostile{index}"));
    // none of these may panic; invalid ones are the defaults
    let scheme = store.work_area();
    let fit = store.auto_fit();
    let precision = store.grid_precision();
    assert!(
      precision.is_finite() && (0.001..=1000.0).contains(&precision),
      "{contents:?}: {precision}"
    );
    if contents.contains("sepia") || contents.contains("LIGHT") || contents.contains("=true\ngrid") {
      assert_eq!(scheme, WorkAreaScheme::Follow, "{contents:?}");
    }
    if contents.contains("banana") || contents.contains("auto-fit=1") || contents.contains("'yes'") {
      assert!(!fit, "{contents:?}");
    }
    let _ = store.manual_page();
    let _ = std::fs::remove_dir_all(directory);
  }
}

#[test]
fn a_valid_value_written_from_outside_reaches_the_watchers_and_a_bad_one_does_not_break_them() {
  let (store, directory) = store_from("[daidalos]\n", "outside");
  let heard = Rc::new(Cell::new(WorkAreaScheme::Follow));
  let fits = Rc::new(Cell::new(false));
  let (heard_in, fits_in) = (Rc::clone(&heard), Rc::clone(&fits));
  store.watch_work_area(move |scheme| heard_in.set(scheme));
  store.watch_auto_fit(move |value| fits_in.set(value));
  store.follow_outside_work_area_changes();
  store.follow_outside_fit_changes();
  store.set_work_area(WorkAreaScheme::Dark);
  assert_eq!(heard.get(), WorkAreaScheme::Dark);
  assert!(store.set_auto_fit(true).is_ok());
  assert!(fits.get());
  // switching quickly back and forth ends in the last value
  for round in 0..200 {
    store.set_work_area(WorkAreaScheme::ALL[round % 3]);
    store.set_auto_fit(round % 2 == 0).unwrap();
  }
  assert_eq!(store.work_area(), WorkAreaScheme::ALL[199 % 3]);
  assert!(!store.auto_fit());
  let _ = std::fs::remove_dir_all(directory);
}

/// The system accent colours of GNOME (libadwaita 1.6): the selection colour is the accent, drawn on the work area.
const ACCENTS: [(&str, [f32; 4]); 9] = [
  ("blue", [0.208, 0.518, 0.894, 1.0]),
  ("teal", [0.129, 0.565, 0.643, 1.0]),
  ("green", [0.227, 0.580, 0.349, 1.0]),
  ("yellow", [0.784, 0.533, 0.0, 1.0]),
  ("orange", [0.929, 0.325, 0.0, 1.0]),
  ("red", [0.898, 0.188, 0.208, 1.0]),
  ("pink", [0.835, 0.176, 0.490, 1.0]),
  ("purple", [0.569, 0.255, 0.675, 1.0]),
  ("slate", [0.435, 0.533, 0.616, 1.0]),
];

#[test]
fn every_scheme_combination_keeps_edges_grid_and_selection_visible() {
  for app_dark in [true, false] {
    for scheme in WorkAreaScheme::ALL {
      for (name, accent) in ACCENTS {
        let palette = crate::style::work_area_palette(scheme, app_dark, accent);
        let edge = crate::test_support::contrast(palette.edge, palette.background);
        let axis = crate::test_support::contrast(palette.grid_axis, palette.background);
        let selection = crate::test_support::contrast(palette.selection, palette.background);
        assert!(edge >= 7.0, "{scheme:?} app dark {app_dark}: edges {edge}");
        assert!(axis >= 1.3, "{scheme:?} app dark {app_dark}: grid axis {axis}");
        // WCAG asks 3:1 for graphics; every GNOME accent should stand out from the background it is drawn on
        assert!(
          selection >= 2.0,
          "{scheme:?} app dark {app_dark} accent {name}: selection {selection:.2}"
        );
      }
    }
  }
}
