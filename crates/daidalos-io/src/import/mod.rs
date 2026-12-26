//! The import pipeline (T-25): STEP solids, STL and 3MF meshes into a document, embedded in the project.
//!
//! Two phases, so the dialog can show the detected size before the user accepts (AC-10.4): [`analyze_import`] (or
//! [`analyze_import_file`]) reads and checks a file and returns an [`ImportPreview`]; [`ImportPreview::apply`] puts its
//! bodies into a [`Document`](daidalos_model::document::Document) and their files into an [`AssetStore`]. See the crate
//! README for the rules.

mod apply;
mod asset;
mod detect;
mod error;
mod naming;
mod options;
mod preview;
mod store;

pub use apply::{ImportReport, ImportedBody};
pub use asset::read_mesh_asset;
pub use detect::{ImportFormat, detect_import_format};
pub use error::ImportError;
pub use options::{ImportLimits, ImportOptions, MAX_IMPORT_BODIES, MAX_IMPORT_FILE_BYTES};
pub use preview::{DetectedSize, ImportPreview, ItemInfo, analyze_import, analyze_import_file, analyze_import_owned};
pub use store::AssetStore;
