//! The project file: a zip with the document as JSON, embedded originals, an optional STEP of the result and an
//! optional thumbnail. Writing is atomic and deterministic; reading is limited and refuses hostile files.

mod assets;
pub(crate) mod atomic;
mod error;
pub(crate) mod layout;
mod limits;
mod migrate;
pub(crate) mod reader;
mod step;
pub(crate) mod survey;
mod writer;

pub use assets::Assets;
pub use error::ProjectError;
pub use limits::Limits;
pub use migrate::{MigrationStep, Migrations};
pub use reader::{ProjectReader, read_project, read_project_bytes};
pub use step::{model_step_bytes, model_step_bytes_locked};
pub(crate) use writer::write_project_with_mode;
pub use writer::{write_project, write_project_bytes};

use daidalos_model::document::Document;

/// The file extension of a project (without the dot).
pub const PROJECT_EXTENSION: &str = "daidalos";

/// Everything a project file holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
  /// The document (timeline, sketches, parameters, bodies).
  pub document: Document,
  /// The embedded originals (`imports/<name>`): STEP, STL and 3MF files the document refers to.
  pub assets: Assets,
  /// A PNG thumbnail, rendered by the caller.
  pub thumbnail: Option<Vec<u8>>,
  /// The B-rep result as one STEP file (see [`model_step_bytes`]); for other tools and as a fallback.
  pub model_step: Option<Vec<u8>>,
  /// The version of the program that wrote the file (stored in the zip comment); at most 64 printable characters.
  pub app_version: Option<String>,
}

impl Project {
  /// A project of a document alone.
  pub fn new(document: Document) -> Self {
    Self {
      document,
      assets: Assets::new(),
      thumbnail: None,
      model_step: None,
      app_version: None,
    }
  }
}
