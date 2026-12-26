//! What the 3MF reader accepts and the writer produces.

use daidalos_model::mesh::{MAX_MESH_TRIANGLES, MAX_MESH_VERTICES};

use crate::project::Limits;

const MIB: u64 = 1024 * 1024;

/// Limits of 3MF files. The zip limits are the project file's ([`Limits`]: file size, entry count, sizes, ratio); the
/// others bound the XML and what is built from it. The defaults are used by [`super::read_3mf`]; tests and special
/// callers can lower them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreeMfLimits {
  /// The zip container: file size, entries, sizes, compression ratio.
  pub zip: Limits,
  /// The largest uncompressed model part (the XML with the mesh).
  pub max_model_bytes: u64,
  /// The largest relationships part.
  pub max_rels_bytes: u64,
  /// The deepest element nesting of any XML part.
  pub max_xml_depth: usize,
  /// The most attributes on one element (namespace declarations count).
  pub max_attributes: usize,
  /// The longest attribute value in bytes.
  pub max_attribute_bytes: usize,
  /// The most relationships in the relationships part.
  pub max_relationships: usize,
  /// The most objects in the resources.
  pub max_objects: usize,
  /// The most build items (and so parts).
  pub max_items: usize,
  /// The most components in all objects together.
  pub max_components: usize,
  /// How many levels of components may be nested below the object of a build item.
  pub max_component_depth: usize,
  /// The most object instances (an item or a component each) that are expanded into meshes.
  pub max_instances: usize,
  /// The most vertices in the file and in the meshes built from it.
  pub max_vertices: usize,
  /// The most triangles in the file and in the meshes built from it.
  pub max_triangles: usize,
  /// The most warnings reported; later ones are dropped.
  pub max_warnings: usize,
}

impl Default for ThreeMfLimits {
  fn default() -> Self {
    Self {
      zip: Limits::default(),
      max_model_bytes: 256 * MIB,
      max_rels_bytes: MIB,
      max_xml_depth: 32,
      max_attributes: 64,
      max_attribute_bytes: 4096,
      max_relationships: 1000,
      max_objects: 10_000,
      max_items: 10_000,
      max_components: 100_000,
      max_component_depth: 4,
      max_instances: 10_000,
      max_vertices: MAX_MESH_VERTICES,
      max_triangles: MAX_MESH_TRIANGLES,
      max_warnings: 50,
    }
  }
}
