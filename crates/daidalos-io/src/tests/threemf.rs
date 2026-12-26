//! Tests of the 3MF reader and writer.

use std::io::{Cursor, Write};

use daidalos_model::mesh::MeshData;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::stl::corners;
use super::support::{cube_mesh, patched, sphere_mesh, zip_with};
use crate::threemf::{
  ImportedMeshes, ThreeMfError, ThreeMfLimits, ThreeMfOptions, ThreeMfPart, ThreeMfUnit, read_3mf, write_3mf_bytes,
  write_3mf_with,
};

const CORE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
const RELS: &str = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
const TYPES: &str =
  "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>";

fn read(bytes: &[u8]) -> Result<ImportedMeshes, ThreeMfError> {
  read_3mf(bytes, &ThreeMfOptions::default())
}

fn read_limited(bytes: &[u8], limits: ThreeMfLimits) -> Result<ImportedMeshes, ThreeMfError> {
  read_3mf(bytes, &ThreeMfOptions { limits })
}

/// The vertices and triangles of a unit cube as `<mesh>` content.
const CUBE_MESH: &str = "<mesh><vertices>\
<vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"1\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/>\
<vertex x=\"0\" y=\"0\" z=\"1\"/><vertex x=\"1\" y=\"0\" z=\"1\"/><vertex x=\"1\" y=\"1\" z=\"1\"/><vertex x=\"0\" y=\"1\" z=\"1\"/>\
</vertices><triangles>\
<triangle v1=\"0\" v2=\"2\" v3=\"1\"/><triangle v1=\"0\" v2=\"3\" v3=\"2\"/><triangle v1=\"4\" v2=\"5\" v3=\"6\"/><triangle v1=\"4\" v2=\"6\" v3=\"7\"/>\
<triangle v1=\"0\" v2=\"1\" v3=\"5\"/><triangle v1=\"0\" v2=\"5\" v3=\"4\"/><triangle v1=\"3\" v2=\"7\" v3=\"6\"/><triangle v1=\"3\" v2=\"6\" v3=\"2\"/>\
<triangle v1=\"0\" v2=\"4\" v3=\"7\"/><triangle v1=\"0\" v2=\"7\" v3=\"3\"/><triangle v1=\"1\" v2=\"2\" v3=\"6\"/><triangle v1=\"1\" v2=\"6\" v3=\"5\"/>\
</triangles></mesh>";

fn model(attributes: &str, resources: &str, build: &str) -> String {
  format!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model {attributes} xmlns=\"{CORE}\"><resources>{resources}</resources><build>{build}</build></model>"
  )
}

fn cube_object(id: u32) -> String {
  format!("<object id=\"{id}\" type=\"model\">{CUBE_MESH}</object>")
}

fn package(model: &str) -> Vec<u8> {
  zip_with(&[
    ("[Content_Types].xml", TYPES.as_bytes()),
    ("_rels/.rels", RELS.as_bytes()),
    ("3D/3dmodel.model", model.as_bytes()),
  ])
}

fn from_xml(attributes: &str, resources: &str, build: &str) -> Result<ImportedMeshes, ThreeMfError> {
  read(&package(&model(attributes, resources, build)))
}

fn bounds(mesh: &MeshData) -> ([f64; 3], [f64; 3]) {
  let bounds = mesh.bounds();
  (bounds.min, bounds.max)
}

fn near(a: [f64; 3], b: [f64; 3]) {
  assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4), "{a:?} != {b:?}");
}

#[test]
fn parts_round_trip_with_volume_area_bounds_and_names() {
  let (cube, sphere) = (cube_mesh(10.0, [1.0, 2.0, 3.0]), sphere_mesh(7.3));
  let bytes = write_3mf_bytes(&[
    ThreeMfPart {
      name: "Cube & <co>",
      mesh: &cube,
    },
    ThreeMfPart {
      name: "Sphere",
      mesh: &sphere,
    },
  ])
  .unwrap();
  let read = read(&bytes).unwrap();
  assert_eq!(read.unit, ThreeMfUnit::Millimeter);
  assert!(read.warnings.is_empty(), "{:?}", read.warnings);
  let names: Vec<_> = read.parts.iter().map(|part| part.name.as_str()).collect();
  assert_eq!(names, ["Cube & <co>", "Sphere"]);
  for (part, original) in read.parts.iter().zip([&cube, &sphere]) {
    assert!(
      corners(&part.mesh) == corners(original),
      "the triangles are kept bit for bit"
    );
    assert_eq!(
      part.mesh.vertex_count(),
      original.vertex_count(),
      "nothing is welded or dropped"
    );
    let (a, b) = (part.mesh.measure(), original.measure());
    assert_eq!((a.area, a.signed_volume, a.bounds), (b.area, b.signed_volume, b.bounds));
  }
  assert!((read.parts[0].mesh.measure().volume().unwrap() - 1000.0).abs() < 1e-6);
}

#[test]
fn the_writer_is_deterministic_and_lays_out_the_package() {
  let sphere = sphere_mesh(5.0);
  let parts = [ThreeMfPart {
    name: "S",
    mesh: &sphere,
  }];
  let (first, second) = (write_3mf_bytes(&parts).unwrap(), write_3mf_bytes(&parts).unwrap());
  assert_eq!(first, second);
  let mut archive = ZipArchive::new(Cursor::new(first)).unwrap();
  let names: Vec<String> = (0..archive.len())
    .map(|at| archive.by_index(at).unwrap().name().unwrap().into_owned())
    .collect();
  assert_eq!(names, ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model"]);
  let time = archive.by_index(0).unwrap().last_modified().unwrap();
  assert_eq!((time.year(), time.month(), time.day()), (1980, 1, 1));
}

#[test]
fn an_open_mesh_is_written_unchanged() {
  let mut cube = cube_mesh(2.0, [0.0; 3]);
  let positions = cube.positions().to_vec();
  let indices = cube.indices()[..30].to_vec();
  cube = MeshData::new(positions, indices).unwrap();
  assert!(!cube.topology().is_watertight());
  let bytes = write_3mf_bytes(&[ThreeMfPart {
    name: "open",
    mesh: &cube,
  }])
  .unwrap();
  let back = read(&bytes).unwrap();
  assert!(corners(&back.parts[0].mesh) == corners(&cube));
}

#[test]
fn the_writer_cleans_names_and_refuses_nothing_to_write() {
  let cube = cube_mesh(1.0, [0.0; 3]);
  let long = "n".repeat(300);
  let bytes = write_3mf_bytes(&[
    ThreeMfPart {
      name: "tab\there\u{7}",
      mesh: &cube,
    },
    ThreeMfPart {
      name: "  ",
      mesh: &cube,
    },
    ThreeMfPart {
      name: &long,
      mesh: &cube,
    },
  ])
  .unwrap();
  let names: Vec<_> = read(&bytes).unwrap().parts.into_iter().map(|part| part.name).collect();
  assert_eq!(names[0], "tabhere");
  assert_eq!(names[1], "Part 2");
  assert_eq!(names[2].len(), 100);
  assert!(matches!(write_3mf_bytes(&[]), Err(ThreeMfError::NothingToWrite)));
}

#[test]
fn units_are_converted_to_millimetres() {
  for (unit, factor, expected) in [
    ("millimeter", 1.0, ThreeMfUnit::Millimeter),
    ("micron", 0.001, ThreeMfUnit::Micron),
    ("centimeter", 10.0, ThreeMfUnit::Centimeter),
    ("meter", 1000.0, ThreeMfUnit::Meter),
    ("inch", 25.4, ThreeMfUnit::Inch),
    ("foot", 304.8, ThreeMfUnit::Foot),
  ] {
    let read = from_xml(&format!("unit=\"{unit}\""), &cube_object(1), "<item objectid=\"1\"/>").unwrap();
    assert_eq!(read.unit, expected);
    near(bounds(&read.parts[0].mesh).1, [factor; 3]);
  }
  let default = from_xml("", &cube_object(1), "<item objectid=\"1\"/>").unwrap();
  near(bounds(&default.parts[0].mesh).1, [1.0; 3]);
  let error = from_xml("unit=\"parsec\"", &cube_object(1), "<item objectid=\"1\"/>").unwrap_err();
  assert!(matches!(error, ThreeMfError::Unsupported(_)), "{error}");
}

#[test]
fn item_transforms_move_rotate_scale_and_mirror() {
  let items = [
    ("1 0 0 0 1 0 0 0 1 10 20 30", [10.0, 20.0, 30.0], [11.0, 21.0, 31.0]),
    ("0 1 0 -1 0 0 0 0 1 0 0 0", [-1.0, 0.0, 0.0], [0.0, 1.0, 1.0]),
    ("2 0 0 0 3 0 0 0 4 1 1 1", [1.0, 1.0, 1.0], [3.0, 4.0, 5.0]),
    ("-1 0 0 0 1 0 0 0 1 0 0 0", [-1.0, 0.0, 0.0], [0.0, 1.0, 1.0]),
  ];
  for (transform, min, max) in items {
    let build = format!("<item objectid=\"1\" transform=\"{transform}\"/>");
    let read = from_xml("", &cube_object(1), &build).unwrap();
    let mesh = &read.parts[0].mesh;
    near(bounds(mesh).0, min);
    near(bounds(mesh).1, max);
    assert!(mesh.topology().is_oriented(), "{transform}: winding stays consistent");
    assert!(mesh.measure().signed_volume > 0.0, "{transform}: still outward");
  }
}

#[test]
fn units_apply_after_the_transform() {
  let build = "<item objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 1 0 0\"/>";
  let read = from_xml("unit=\"inch\"", &cube_object(1), build).unwrap();
  near(bounds(&read.parts[0].mesh).0, [25.4, 0.0, 0.0]);
}

#[test]
fn components_are_placed_and_nested() {
  let resources = format!(
    "{}<object id=\"2\"><components><component objectid=\"1\"/>\
     <component objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 5 0 0\"/></components></object>\
     <object id=\"3\" name=\"Pair\"><components><component objectid=\"2\" transform=\"1 0 0 0 1 0 0 0 1 0 7 0\"/></components></object>",
    cube_object(1)
  );
  let read = from_xml(
    "",
    &resources,
    "<item objectid=\"3\" transform=\"1 0 0 0 1 0 0 0 1 0 0 1\"/>",
  )
  .unwrap();
  assert_eq!(read.parts.len(), 1);
  let part = &read.parts[0];
  assert_eq!(
    (part.name.as_str(), part.object_id, part.mesh.triangle_count()),
    ("Pair", 3, 24)
  );
  near(bounds(&part.mesh).0, [0.0, 7.0, 1.0]);
  near(bounds(&part.mesh).1, [6.0, 8.0, 2.0]);
}

#[test]
fn component_depth_cycles_and_missing_objects_are_refused() {
  let chain = |levels: u32| {
    let mut resources = cube_object(1);
    for level in 2..=levels {
      resources.push_str(&format!(
        "<object id=\"{level}\"><components><component objectid=\"{}\"/></components></object>",
        level - 1
      ));
    }
    from_xml("", &resources, &format!("<item objectid=\"{levels}\"/>"))
  };
  assert!(chain(5).is_ok(), "four levels of components are fine");
  assert!(matches!(chain(6), Err(ThreeMfError::Limit(_))));
  let cycle = "<object id=\"1\"><components><component objectid=\"2\"/></components></object>\
               <object id=\"2\"><components><component objectid=\"1\"/></components></object>";
  assert!(matches!(
    from_xml("", cycle, "<item objectid=\"1\"/>"),
    Err(ThreeMfError::Limit(_))
  ));
  let missing = format!(
    "{}<object id=\"2\"><components><component objectid=\"9\"/></components></object>",
    cube_object(1)
  );
  assert!(matches!(
    from_xml("", &missing, "<item objectid=\"2\"/>"),
    Err(ThreeMfError::Model(_))
  ));
  assert!(matches!(
    from_xml("", &cube_object(1), "<item objectid=\"4\"/>"),
    Err(ThreeMfError::Model(_))
  ));
}

#[test]
fn an_exploding_component_tree_is_stopped_by_the_instance_limit() {
  let mut resources = cube_object(1);
  for level in 2..=4 {
    let components = format!("<component objectid=\"{}\"/>", level - 1).repeat(50);
    resources.push_str(&format!(
      "<object id=\"{level}\"><components>{components}</components></object>"
    ));
  }
  let error = from_xml("", &resources, "<item objectid=\"4\"/>").unwrap_err();
  assert!(matches!(error, ThreeMfError::Limit(_)), "{error}");
}

#[test]
fn without_build_items_every_unused_model_object_is_imported() {
  let resources = format!(
    "{}{}<object id=\"3\"><components><component objectid=\"2\"/></components></object>",
    cube_object(1),
    cube_object(2)
  );
  let read = from_xml("", &resources, "").unwrap();
  let ids: Vec<_> = read.parts.iter().map(|part| part.object_id).collect();
  assert_eq!(ids, [1, 3]);
  assert!(read.warnings.iter().any(|warning| warning.contains("no build items")));
}

#[test]
fn other_object_types_materials_and_extensions_are_skipped_with_warnings() {
  let resources = format!(
    "<basematerials id=\"9\"><base name=\"red\" displaycolor=\"#FF0000\"/></basematerials>\
     <object id=\"1\" pid=\"9\" pindex=\"0\" name=\"Body\">{CUBE_MESH}</object>\
     <object id=\"2\" type=\"support\">{CUBE_MESH}</object>\
     <object id=\"3\" type=\"model\"/>"
  );
  let build = "<item objectid=\"1\"/><item objectid=\"2\"/><item objectid=\"3\"/>";
  let attributes = "requiredextensions=\"m\" xmlns:m=\"http://schemas.microsoft.com/3dmanufacturing/material/2015/02\" xml:lang=\"en\"";
  let read = from_xml(attributes, &resources, build).unwrap();
  assert_eq!(read.parts.len(), 1);
  let text = read.warnings.join(" | ");
  for expected in [
    "materials",
    "basematerials",
    "support",
    "no triangles",
    "extension namespace",
    "requires the extensions",
  ] {
    assert!(text.contains(expected), "{expected} in {text}");
  }
}

#[test]
fn another_producers_layout_with_prefixes_is_read() {
  let xml = format!(
    "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- made elsewhere -->\n\
     <c:model xmlns:c=\"{CORE}\" xmlns:p=\"http://schemas.microsoft.com/3dmanufacturing/production/2015/06\" \
     xmlns:other=\"urn:x\" unit='centimeter' xml:lang=\"de\" requiredextensions=\"\">\n\
     <c:metadata name=\"Title\">Teil &amp; so</c:metadata>\n\
     <c:resources>\n<c:object id=\"7\" type=\"model\" name=\"Quader\" other:thing=\"1\">\n<c:mesh>\n<c:vertices>\n\
     <c:vertex x=\"0\" y=\"0\" z=\"0\"></c:vertex><c:vertex x=\"1.5e0\" y=\"0\" z=\"0\"/><c:vertex x=\"0\" y=\"2\" z=\"0\"/><c:vertex x=\"0\" y=\"0\" z=\"3\"/>\n\
     </c:vertices>\n<c:triangles>\n<c:triangle v1=\"0\" v2=\"2\" v3=\"1\"/><c:triangle v1=\"0\" v2=\"1\" v3=\"3\"/>\
     <c:triangle v1=\"1\" v2=\"2\" v3=\"3\"/><c:triangle v1=\"2\" v2=\"0\" v3=\"3\"/>\n</c:triangles>\n</c:mesh>\n</c:object>\n\
     <other:thing><c:object id=\"99\"/></other:thing>\n</c:resources>\n\
     <c:build p:UUID=\"x\"><c:item objectid=\"7\" printable=\"1\" partnumber=\"P-1\"/></c:build>\n</c:model>"
  );
  let rels = "<Relationships xmlns='http://schemas.openxmlformats.org/package/2006/relationships'>\
              <Relationship Id=\"a\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail\" Target=\"/Metadata/t.png\"/>\
              <Relationship Id=\"b\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\" Target=\"/Objects/part.model\"/></Relationships>";
  let bytes = zip_with(&[
    ("Metadata/t.png", b"\x89PNG not really"),
    ("_rels/.rels", rels.as_bytes()),
    ("[Content_Types].xml", TYPES.as_bytes()),
    ("Objects/part.model", xml.as_bytes()),
  ]);
  let read = read(&bytes).unwrap();
  assert_eq!(read.unit, ThreeMfUnit::Centimeter);
  let part = &read.parts[0];
  assert_eq!((part.name.as_str(), part.mesh.triangle_count()), ("Quader", 4));
  near(bounds(&part.mesh).1, [15.0, 20.0, 30.0]);
  assert!((part.mesh.measure().volume().unwrap() - 15.0 * 20.0 * 30.0 / 6.0).abs() < 1e-3);
}

#[test]
fn the_model_part_is_found_without_relationships_and_a_wrong_relationship_is_an_error() {
  let xml = model("", &cube_object(1), "<item objectid=\"1\"/>");
  let bare = zip_with(&[("3D/3dmodel.model", xml.as_bytes())]);
  let loaded = read(&bare).unwrap();
  assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
  let wrong = zip_with(&[
    (
      "_rels/.rels",
      RELS.replace("/3D/3dmodel.model", "/3D/missing.model").as_bytes(),
    ),
    ("3D/3dmodel.model", xml.as_bytes()),
  ]);
  assert!(matches!(
    read_3mf(&wrong, &ThreeMfOptions::default()),
    Err(ThreeMfError::Model(_))
  ));
  let external = zip_with(&[
    (
      "_rels/.rels",
      RELS.replace("Id=", "TargetMode=\"External\" Id=").as_bytes(),
    ),
    ("3D/3dmodel.model", xml.as_bytes()),
  ]);
  assert!(
    read(&external).is_ok(),
    "an external target is not a part, the default is used"
  );
  let none = zip_with(&[("readme.txt", b"hello")]);
  assert!(matches!(read(&none), Err(ThreeMfError::NotA3mf(_))));
  let upper = zip_with(&[("3d/3DMODEL.model", xml.as_bytes())]);
  assert!(read(&upper).is_ok(), "part names are case-insensitive");
}

fn hostile(resources: &str, build: &str) -> ThreeMfError {
  from_xml("", resources, build).unwrap_err()
}

#[test]
fn entity_expansion_is_impossible() {
  let laughs = "<?xml version=\"1.0\"?><!DOCTYPE lolz [<!ENTITY lol \"lol\"><!ENTITY lol2 \"&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;\">\
                <!ENTITY lol3 \"&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;\">]>";
  let xml = format!("{laughs}<model xmlns=\"{CORE}\" unit=\"&lol3;\"><resources/><build/></model>");
  let error = read(&package(&xml)).unwrap_err();
  assert!(matches!(error, ThreeMfError::Unsupported(_)), "{error}");
  let external = format!("<!DOCTYPE m SYSTEM \"file:///etc/passwd\"><model xmlns=\"{CORE}\"/>");
  assert!(matches!(read(&package(&external)), Err(ThreeMfError::Unsupported(_))));
  let undeclared = model("unit=\"&lol;\"", "", "");
  assert!(matches!(read(&package(&undeclared)), Err(ThreeMfError::Xml(_))));
  let xxe = model("", "<object id=\"1\" name=\"&xxe;\"/>", "");
  assert!(matches!(read(&package(&xxe)), Err(ThreeMfError::Xml(_))));
}

#[test]
fn deep_nesting_is_refused_without_overflowing_the_stack() {
  let deep = format!("{}{}", "<a>".repeat(100_000), "</a>".repeat(100_000));
  let error = hostile(&deep, "");
  assert!(matches!(error, ThreeMfError::Limit(_)), "{error}");
  let skipped = format!(
    "<object id=\"1\"><x:q xmlns:x=\"urn:x\">{}{}</x:q></object>",
    "<x:a>".repeat(40),
    "</x:a>".repeat(40)
  );
  assert!(matches!(hostile(&skipped, ""), ThreeMfError::Limit(_)));
}

#[test]
fn attribute_counts_and_sizes_are_limited() {
  let many: String = (0..200).map(|at| format!(" a{at}=\"1\"")).collect();
  let error = hostile(&format!("<object id=\"1\"{many}/>"), "");
  assert!(matches!(error, ThreeMfError::Limit(_)), "{error}");
  let long = "x".repeat(100_000);
  let error = hostile(&format!("<object id=\"1\" name=\"{long}\"/>"), "");
  assert!(matches!(error, ThreeMfError::Limit(_)), "{error}");
  let duplicate = hostile("<object id=\"1\" id=\"2\"/>", "");
  assert!(matches!(duplicate, ThreeMfError::Xml(_)), "{duplicate}");
}

#[test]
fn huge_counts_are_stopped_at_the_limit() {
  let limits = ThreeMfLimits {
    max_vertices: 5,
    ..ThreeMfLimits::default()
  };
  let bytes = package(&model("", &cube_object(1), "<item objectid=\"1\"/>"));
  assert!(matches!(read_limited(&bytes, limits), Err(ThreeMfError::Limit(_))));
  let limits = ThreeMfLimits {
    max_triangles: 11,
    ..ThreeMfLimits::default()
  };
  assert!(matches!(read_limited(&bytes, limits), Err(ThreeMfError::Limit(_))));
  for (name, limits) in [
    (
      "objects",
      ThreeMfLimits {
        max_objects: 1,
        ..ThreeMfLimits::default()
      },
    ),
    (
      "items",
      ThreeMfLimits {
        max_items: 1,
        ..ThreeMfLimits::default()
      },
    ),
    (
      "components",
      ThreeMfLimits {
        max_components: 1,
        ..ThreeMfLimits::default()
      },
    ),
  ] {
    let resources = format!(
      "{}{}<object id=\"3\"><components><component objectid=\"1\"/><component objectid=\"2\"/></components></object>",
      cube_object(1),
      cube_object(2)
    );
    let bytes = package(&model("", &resources, "<item objectid=\"1\"/><item objectid=\"2\"/>"));
    assert!(
      matches!(read_limited(&bytes, limits), Err(ThreeMfError::Limit(_))),
      "{name}"
    );
  }
  let model_limit = ThreeMfLimits {
    max_model_bytes: 100,
    ..ThreeMfLimits::default()
  };
  assert!(matches!(read_limited(&bytes, model_limit), Err(ThreeMfError::Limit(_))));
}

#[test]
fn bad_values_and_indices_are_model_errors() {
  let mesh = |vertex: &str, triangle: &str| {
    format!(
      "<object id=\"1\"><mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/>{vertex}</vertices>\
       <triangles>{triangle}</triangles></mesh></object>"
    )
  };
  let good_vertex = "<vertex x=\"0\" y=\"1\" z=\"0\"/>";
  let good_triangle = "<triangle v1=\"0\" v2=\"1\" v3=\"2\"/>";
  let build = "<item objectid=\"1\"/>";
  assert!(from_xml("", &mesh(good_vertex, good_triangle), build).is_ok());
  for triangle in [
    "<triangle v1=\"0\" v2=\"1\" v3=\"3\"/>",
    "<triangle v1=\"0\" v2=\"1\" v3=\"4294967295\"/>",
    "<triangle v1=\"-1\" v2=\"1\" v3=\"2\"/>",
    "<triangle v1=\"0\" v2=\"1\"/>",
    "<triangle v1=\"0\" v2=\"1.5\" v3=\"2\"/>",
    "<triangle v1=\"99999999999999999999\" v2=\"1\" v3=\"2\"/>",
  ] {
    let error = from_xml("", &mesh(good_vertex, triangle), build).unwrap_err();
    assert!(matches!(error, ThreeMfError::Model(_)), "{triangle}: {error}");
  }
  for vertex in [
    "<vertex x=\"nan\" y=\"0\" z=\"0\"/>",
    "<vertex x=\"inf\" y=\"0\" z=\"0\"/>",
    "<vertex x=\"1e999\" y=\"0\" z=\"0\"/>",
    "<vertex x=\"2e9\" y=\"0\" z=\"0\"/>",
    "<vertex x=\"abc\" y=\"0\" z=\"0\"/>",
    "<vertex x=\"0\" y=\"0\"/>",
    "<vertex/>",
  ] {
    let error = from_xml("", &mesh(vertex, good_triangle), build).unwrap_err();
    assert!(matches!(error, ThreeMfError::Model(_)), "{vertex}: {error}");
    assert!(error.to_string().contains("near byte"), "{error}");
  }
}

#[test]
fn structural_mistakes_are_refused() {
  let build = "<item objectid=\"1\"/>";
  let cases: [(&str, String); 6] = [
    ("duplicate ids", format!("{}{}", cube_object(1), cube_object(1))),
    ("no id", format!("<object>{CUBE_MESH}</object>")),
    ("bad id", format!("<object id=\"x\">{CUBE_MESH}</object>")),
    (
      "two meshes",
      format!("<object id=\"1\">{CUBE_MESH}{CUBE_MESH}</object>"),
    ),
    (
      "mesh and components",
      format!("<object id=\"1\">{CUBE_MESH}<components><component objectid=\"1\"/></components></object>"),
    ),
    (
      "path to another file",
      "<object id=\"1\"><components><component objectid=\"2\" path=\"/3D/Objects/o.model\"/></components></object>"
        .to_string(),
    ),
  ];
  for (name, resources) in cases {
    assert!(from_xml("", &resources, build).is_err(), "{name}");
  }
  let production = from_xml(
    "xmlns:p=\"urn:p\"",
    &cube_object(1),
    "<item objectid=\"1\" p:path=\"/3D/Objects/o.model\"/>",
  )
  .unwrap_err();
  assert!(matches!(production, ThreeMfError::Unsupported(_)), "{production}");
  for transform in [
    "1 0 0 0 1 0 0 0 1",
    "a b c d e f g h i j k l",
    "1 0 0 0 1 0 0 0 1 0 0 nan",
    "0 0 0 0 0 0 0 0 0 1 2 3",
  ] {
    let error = from_xml(
      "",
      &cube_object(1),
      &format!("<item objectid=\"1\" transform=\"{transform}\"/>"),
    )
    .unwrap_err();
    assert!(matches!(error, ThreeMfError::Model(_)), "{transform}: {error}");
  }
}

#[test]
fn a_part_that_is_not_a_model_is_refused() {
  for xml in [
    "".to_string(),
    "not xml at all".to_string(),
    "<model/>".to_string(),
    format!("<other xmlns=\"{CORE}\"/>"),
    format!("<model xmlns=\"{CORE}\"/><model xmlns=\"{CORE}\"/>"),
    format!("<model xmlns=\"{CORE}\"><resources></model>"),
  ] {
    assert!(read(&package(&xml)).is_err(), "{xml}");
  }
  let not_utf8 = zip_with(&[("3D/3dmodel.model", &[0xFF, 0xFE, b'<', 0, b'm', 0])]);
  assert!(matches!(read(&not_utf8), Err(ThreeMfError::Xml(_))));
  let empty_mesh = from_xml(
    "",
    "<object id=\"1\"><mesh><vertices/><triangles/></mesh></object>",
    "<item objectid=\"1\"/>",
  );
  assert!(empty_mesh.is_err());
}

#[test]
fn a_model_cut_at_any_length_is_an_error_not_a_panic() {
  let xml = model("", &cube_object(1), "<item objectid=\"1\"/>");
  let complete = xml.trim_end().len();
  for length in 0..complete {
    if xml.is_char_boundary(length) {
      let result = read(&package(&xml[..length]));
      assert!(result.is_err(), "length {length}");
    }
  }
  assert!(read(&package(&xml)).is_ok());
}

#[test]
fn a_zip_cut_at_any_length_is_an_error_not_a_panic() {
  let cube = cube_mesh(3.0, [0.0; 3]);
  let bytes = write_3mf_bytes(&[ThreeMfPart { name: "c", mesh: &cube }]).unwrap();
  for length in 0..bytes.len() {
    assert!(read(&bytes[..length]).is_err(), "length {length}");
  }
  assert!(read(&bytes).is_ok());
}

#[test]
fn garbage_is_refused() {
  assert!(matches!(read(b""), Err(ThreeMfError::NotA3mf(_))));
  assert!(matches!(read(b"hello world"), Err(ThreeMfError::NotA3mf(_))));
  assert!(matches!(read(&[0xFF; 5000]), Err(ThreeMfError::NotA3mf(_))));
  let mut bytes = package(&model("", &cube_object(1), "<item objectid=\"1\"/>"));
  for at in (0..bytes.len()).step_by(7) {
    let saved = bytes[at];
    bytes[at] ^= 0xA5;
    let _ = read(&bytes);
    bytes[at] = saved;
  }
  let limits = ThreeMfLimits {
    zip: crate::project::Limits {
      max_file_bytes: 100,
      ..crate::project::Limits::default()
    },
    ..ThreeMfLimits::default()
  };
  assert!(matches!(read_limited(&bytes, limits), Err(ThreeMfError::Limit(_))));
}

#[test]
fn a_zip_bomb_is_refused_by_its_ratio_and_size() {
  let blanks = vec![b' '; 20 * 1024 * 1024];
  let mut xml = model("", &cube_object(1), "<item objectid=\"1\"/>").into_bytes();
  xml.extend_from_slice(&blanks);
  let bytes = zip_with(&[("_rels/.rels", RELS.as_bytes()), ("3D/3dmodel.model", &xml)]);
  assert!(bytes.len() < 200_000, "the bomb is small: {}", bytes.len());
  let error = read(&bytes).unwrap_err();
  assert!(
    matches!(&error, ThreeMfError::Limit(text) if text.contains("zip bomb")),
    "{error}"
  );
  let zeros = vec![0_u8; 1024 * 1024];
  let names: Vec<String> = (0..50).map(|at| format!("Metadata/z{at}.bin")).collect();
  let mut entries: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), zeros.as_slice())).collect();
  let valid = model("", &cube_object(1), "<item objectid=\"1\"/>");
  entries.push(("3D/3dmodel.model", valid.as_bytes()));
  let error = read(&zip_with(&entries)).unwrap_err();
  assert!(
    matches!(&error, ThreeMfError::Limit(text) if text.contains("together")),
    "{error}"
  );
}

#[test]
fn entry_counts_and_total_sizes_are_limited() {
  let xml = model("", &cube_object(1), "<item objectid=\"1\"/>");
  let names: Vec<String> = (0..5000).map(|at| format!("Metadata/{at}.txt")).collect();
  let mut entries: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), b"x".as_slice())).collect();
  entries.push(("3D/3dmodel.model", xml.as_bytes()));
  assert!(matches!(read(&zip_with(&entries)), Err(ThreeMfError::Limit(_))));
  let limits = ThreeMfLimits {
    zip: crate::project::Limits {
      max_total_bytes: 1000,
      ..crate::project::Limits::default()
    },
    ..ThreeMfLimits::default()
  };
  let filler = [7_u8; 800];
  let bytes = zip_with(&[
    ("a.bin", &filler),
    ("b.bin", &filler),
    ("3D/3dmodel.model", xml.as_bytes()),
  ]);
  assert!(matches!(read_limited(&bytes, limits), Err(ThreeMfError::Limit(_))));
  let entry_limit = ThreeMfLimits {
    zip: crate::project::Limits {
      max_entry_bytes: 500,
      ..crate::project::Limits::default()
    },
    ..ThreeMfLimits::default()
  };
  assert!(matches!(read_limited(&bytes, entry_limit), Err(ThreeMfError::Limit(_))));
}

fn renamed(name: &str) -> Result<ImportedMeshes, ThreeMfError> {
  let stand_in = "z".repeat(name.len());
  let xml = model("", &cube_object(1), "<item objectid=\"1\"/>");
  let bytes = zip_with(&[(&stand_in, b"content"), ("3D/3dmodel.model", xml.as_bytes())]);
  read(&patched(&bytes, &stand_in, name))
}

#[test]
fn unsafe_entry_names_are_refused_but_plain_odd_names_are_not() {
  for name in [
    "../evil.txt",
    "a/../../evil",
    "/abs/olute",
    "a//b",
    "a/./b",
    "C:x",
    "a\\b",
    "a\u{1}b",
    "a/b/",
    "./x",
  ] {
    if name.ends_with('/') {
      continue;
    }
    let error = renamed(name).unwrap_err();
    assert!(matches!(error, ThreeMfError::UnsafeEntry(_)), "{name:?}: {error}");
  }
  for name in ["Metadata/my picture.png", "Metadata/Übersicht.png", "Metadata/.hidden"] {
    assert!(renamed(name).is_ok(), "{name}");
  }
  let long = "a".repeat(400);
  assert!(matches!(renamed(&long), Err(ThreeMfError::UnsafeEntry(_))));
}

#[test]
fn duplicate_names_and_folder_entries_are_handled() {
  let xml = model("", &cube_object(1), "<item objectid=\"1\"/>");
  let bytes = zip_with(&[("aaaa", b"1"), ("bbbb", b"2"), ("3D/3dmodel.model", xml.as_bytes())]);
  let error = read(&patched(&bytes, "bbbb", "aaaa")).unwrap_err();
  assert!(
    matches!(error, ThreeMfError::UnsafeEntry(_) | ThreeMfError::Corrupt(_)),
    "{error}"
  );
  let error = read(&patched(&bytes, "bbbb", "AAAA")).unwrap_err();
  assert!(matches!(error, ThreeMfError::UnsafeEntry(_)), "{error}");
  let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
  let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
  zip.add_directory("3D/", options).unwrap();
  zip.start_file("3D/3dmodel.model", options).unwrap();
  zip.write_all(xml.as_bytes()).unwrap();
  assert!(
    read(&zip.finish().unwrap().into_inner()).is_ok(),
    "folder entries are fine"
  );
}

#[test]
fn links_and_encrypted_entries_are_refused() {
  let xml = model("", &cube_object(1), "<item objectid=\"1\"/>");
  let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
  let options = SimpleFileOptions::default();
  zip.start_file("3D/3dmodel.model", options).unwrap();
  zip.write_all(xml.as_bytes()).unwrap();
  zip.add_symlink("Metadata/link", "/etc/passwd", options).unwrap();
  let error = read(&zip.finish().unwrap().into_inner()).unwrap_err();
  assert!(
    matches!(&error, ThreeMfError::UnsafeEntry(text) if text.contains("symbolic link")),
    "{error}"
  );
  let mut bytes = package(&xml);
  let mut at = 0;
  while let Some(offset) = bytes[at..].windows(4).position(|window| window == b"PK\x01\x02") {
    bytes[at + offset + 8] |= 1;
    at += offset + 4;
  }
  let error = read(&bytes).unwrap_err();
  assert!(
    matches!(&error, ThreeMfError::UnsafeEntry(text) if text.contains("encrypted")),
    "{error}"
  );
}

#[test]
fn hidden_bytes_zip64_and_lying_sizes_are_refused() {
  let bytes = package(&model("", &cube_object(1), "<item objectid=\"1\"/>"));
  let mut trailing = bytes.clone();
  trailing.extend_from_slice(b"hidden");
  assert!(read(&trailing).is_err());
  let end = bytes.windows(4).rposition(|window| window == b"PK\x05\x06").unwrap();
  let mut locator = b"PK\x06\x07".to_vec();
  locator.extend_from_slice(&[0; 16]);
  let mut zip64 = bytes[..end].to_vec();
  zip64.extend(locator);
  zip64.extend_from_slice(&bytes[end..]);
  assert!(matches!(read(&zip64), Err(ThreeMfError::Limit(_))));
  // Claim 10 bytes less than the model has in both headers: the content then does not have its declared size.
  let model_size = model("", &cube_object(1), "<item objectid=\"1\"/>").len() as u32;
  let mut lying = bytes.clone();
  let needle = model_size.to_le_bytes();
  let mut changed = 0;
  for at in 0..lying.len() - 4 {
    if lying[at..at + 4] == needle {
      lying[at..at + 4].copy_from_slice(&(model_size - 10).to_le_bytes());
      changed += 1;
    }
  }
  assert!(changed >= 2);
  assert!(read(&lying).is_err());
}

#[test]
fn a_big_model_reads_in_reasonable_time() {
  let sphere = sphere_mesh(10.0);
  let mut positions = Vec::new();
  let mut indices = Vec::new();
  for copy in 0..450_u32 {
    let base = positions.len() as u32;
    positions.extend(
      sphere
        .positions()
        .iter()
        .map(|[x, y, z]| [x + copy as f32 * 25.0, *y, *z]),
    );
    indices.extend(sphere.indices().iter().map(|index| index + base));
  }
  let big = MeshData::new(positions, indices).unwrap();
  assert!(big.triangle_count() > 150_000);
  let bytes = write_3mf_bytes(&[ThreeMfPart {
    name: "big",
    mesh: &big,
  }])
  .unwrap();
  let read = read(&bytes).unwrap();
  assert_eq!(read.parts[0].mesh.triangle_count(), big.triangle_count());
  assert!(corners(&read.parts[0].mesh) == corners(&big));
}

#[test]
fn xml_invalid_characters_are_stripped_from_names() {
  let cube = cube_mesh(1.0, [0.0; 3]);
  let bytes = write_3mf_bytes(&[ThreeMfPart {
    name: "a\u{fffe}b\u{ffff}c",
    mesh: &cube,
  }])
  .unwrap();
  assert_eq!(read(&bytes).unwrap().parts[0].name, "abc");
  let xml = model(
    "",
    "<object id=\"1\" name=\"x\u{ffff}y\">MESH</object>"
      .replace("MESH", CUBE_MESH)
      .as_str(),
    "<item objectid=\"1\"/>",
  );
  assert_eq!(read(&package(&xml)).unwrap().parts[0].name, "xy");
}

#[test]
fn the_writer_refuses_a_model_the_reader_would_refuse() {
  let cube = cube_mesh(1.0, [0.0; 3]);
  let parts = [ThreeMfPart { name: "c", mesh: &cube }];
  let limits = ThreeMfLimits {
    max_model_bytes: 500,
    ..ThreeMfLimits::default()
  };
  let error = write_3mf_with(&parts, Cursor::new(Vec::new()), &limits).unwrap_err();
  assert!(
    matches!(error, ThreeMfError::Invalid(ref text) if text.contains("model part")),
    "{error}"
  );
  let exact = write_3mf_bytes(&parts).unwrap();
  let size = {
    let mut archive = ZipArchive::new(Cursor::new(exact)).unwrap();
    archive.by_name("3D/3dmodel.model").unwrap().size()
  };
  let fits = ThreeMfLimits {
    max_model_bytes: size,
    ..ThreeMfLimits::default()
  };
  let bytes = write_3mf_with(&parts, Cursor::new(Vec::new()), &fits)
    .unwrap()
    .into_inner();
  assert!(read_limited(&bytes, fits).is_ok());
}

#[test]
fn the_next_model_relationship_is_tried_when_the_first_part_is_missing() {
  let xml = model("", &cube_object(1), "<item objectid=\"1\"/>");
  let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
              <Relationship Id=\"a\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\" Target=\"/Gone.model\"/>\
              <Relationship Id=\"b\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\" Target=\"/Here.model\"/></Relationships>";
  let bytes = zip_with(&[("_rels/.rels", rels.as_bytes()), ("Here.model", xml.as_bytes())]);
  assert_eq!(read(&bytes).unwrap().parts.len(), 1);
}
