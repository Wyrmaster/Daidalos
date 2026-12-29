//! Turning the session into a project file and a project file into a session (no widgets).

use super::decision::UNTITLED;
use crate::session::Session;
use daidalos_io::import::AssetStore;
use daidalos_io::project::{Assets, Project, ProjectError, model_step_bytes, write_project};
use daidalos_model::document::Document;
use daidalos_model::rebuild::Model;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The extension a project file always gets (with the dot).
const DOTTED_EXTENSION: &str = ".daidalos";

/// What a save writes, captured on the main thread so it is exactly what the user sees: the document, the files it
/// embeds (shared, not copied), the newest model when it is current, a thumbnail. Turning it into a file (the STEP of
/// the model under the kernel lock, zip, compression) is done by [`SaveSnapshot::write`] on a worker thread.
pub struct SaveSnapshot {
  document: Arc<Document>,
  assets: Assets,
  model: Option<Arc<Model>>,
  thumbnail: Option<Vec<u8>>,
  serial: u64,
}

impl SaveSnapshot {
  /// Captures the session. The STEP part is only kept when no rebuild runs or waits (`Session::current_model`); a
  /// project saved during a rebuild has none and is rebuilt on opening.
  pub fn capture(session: &Session, thumbnail: Option<Vec<u8>>) -> Self {
    let serial = session.serial();
    let document = session.document();
    Self {
      assets: session.assets().for_document(&document),
      model: session.current_model(),
      document,
      thumbnail,
      serial,
    }
  }

  /// The `Session::serial` at capture time.
  pub fn serial(&self) -> u64 {
    self.serial
  }

  /// The project to write. Takes the kernel lock when there is a model.
  pub fn project(&self) -> Result<Project, ProjectError> {
    let model_step = match &self.model {
      Some(model) => model_step_bytes(&self.document, model)?,
      None => None,
    };
    Ok(Project {
      assets: self.assets.clone(),
      model_step,
      thumbnail: self.thumbnail.clone(),
      app_version: Some(crate::about::app_version().to_string()),
      ..Project::new((*self.document).clone())
    })
  }

  /// Builds the project and writes it atomically to `path`.
  pub fn write(&self, path: &Path) -> Result<(), ProjectError> {
    write_project(path, &self.project()?)
  }
}

/// Loads `project` into the session as the document being worked on.
pub fn open_project(session: &Session, project: Project) {
  session.load_project(project.document, AssetStore::from_assets(project.assets), false);
}

/// `path` with the project extension added when it has none (a name typed into the save dialog).
pub fn with_extension(path: PathBuf) -> PathBuf {
  let named = path
    .file_name()
    .and_then(|name| name.to_str())
    .is_some_and(|name| name.to_lowercase().ends_with(DOTTED_EXTENSION));
  if named {
    return path;
  }
  let mut text = path.into_os_string();
  text.push(DOTTED_EXTENSION);
  PathBuf::from(text)
}

/// The name shown in the title: the file name without its extension, or the untitled name.
pub fn display_name(path: Option<&Path>) -> String {
  path
    .and_then(|path| path.file_stem())
    .and_then(|name| name.to_str())
    .map_or_else(|| UNTITLED.to_string(), str::to_string)
}

#[cfg(test)]
mod tests {
  use super::*;
  use daidalos_io::project::{read_project_bytes, write_project_bytes};

  #[test]
  fn the_session_survives_a_save_and_an_open() {
    let session = Session::new();
    let project = SaveSnapshot::capture(&session, None).project().expect("project");
    let bytes = write_project_bytes(&project).expect("bytes");
    let read = read_project_bytes(&bytes).expect("read");
    open_project(&session, read);
    assert_eq!(*session.document(), Document::new());
    assert!(!session.is_dirty());
  }

  #[test]
  fn the_project_embeds_the_files_the_document_uses_and_no_others() {
    let session = Session::new();
    let mut document = Document::new();
    document.import_step_body("Imported", "part.step".to_string()).unwrap();
    let assets = AssetStore::new();
    assets.insert("part.step", b"step".to_vec());
    assets.insert("unused.step", b"other".to_vec());
    session.load_project(document, assets, false);
    let project = SaveSnapshot::capture(&session, None).project().expect("project");
    assert_eq!(project.assets.get("part.step"), Some(&b"step"[..]));
    assert!(project.assets.get("unused.step").is_none());
    assert!(
      project.model_step.is_none(),
      "no model is current while the rebuild runs"
    );
  }

  #[test]
  fn a_snapshot_is_the_state_at_capture_and_the_serial_shows_later_edits() {
    let session = Session::new();
    let before = SaveSnapshot::capture(&session, None);
    session
      .edit("Add parameter", |document| {
        document.set_parameter(daidalos_model::parameters::Parameter {
          name: "width".into(),
          expression: "10 mm".into(),
          unit: daidalos_model::expr::Unit::Mm,
          comment: String::new(),
        })?;
        Ok(())
      })
      .unwrap();
    assert_ne!(
      before.serial(),
      session.serial(),
      "an edit after the capture is noticed"
    );
    let project = before.project().unwrap();
    assert!(
      project.document.parameters().is_empty(),
      "the file holds what was captured"
    );
    assert_eq!(
      *session.document().parameters().first().map(|p| &p.name).unwrap(),
      "width"
    );
  }

  #[test]
  fn the_thumbnail_goes_into_the_project() {
    let session = Session::new();
    let png = tiny_png();
    let project = SaveSnapshot::capture(&session, Some(png.clone())).project().unwrap();
    let read = read_project_bytes(&write_project_bytes(&project).unwrap()).unwrap();
    assert_eq!(read.thumbnail, Some(png));
  }

  /// A 1 x 1 PNG.
  fn tiny_png() -> Vec<u8> {
    vec![
      0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8,
      6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 13, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff,
      0x3f, 0, 5, 0xfe, 2, 0xfe, 0xa7, 0x35, 0x81, 0x84, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ]
  }

  #[test]
  fn the_extension_is_added_once() {
    assert_eq!(
      with_extension(PathBuf::from("/a/part")),
      PathBuf::from("/a/part.daidalos")
    );
    assert_eq!(
      with_extension(PathBuf::from("/a/part.DAIDALOS")),
      PathBuf::from("/a/part.DAIDALOS")
    );
    assert_eq!(
      with_extension(PathBuf::from("/a/part.stl")),
      PathBuf::from("/a/part.stl.daidalos")
    );
  }

  #[test]
  fn the_title_names_the_file() {
    assert_eq!(display_name(Some(Path::new("/a/bracket.daidalos"))), "bracket");
    assert_eq!(display_name(None), "Untitled");
  }
}
