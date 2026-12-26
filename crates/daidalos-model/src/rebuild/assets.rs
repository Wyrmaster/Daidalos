//! Where the rebuild gets the files an imported step refers to.

/// Gives the bytes of an embedded file (`imports/<asset>` of the project). The project reader of `daidalos-io`
/// implements it; the tests use a map.
pub trait AssetSource: Send + Sync {
  /// The content of the asset, or why it cannot be read.
  fn read(&self, name: &str) -> Result<Vec<u8>, String>;
}
