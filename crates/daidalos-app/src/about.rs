//! About dialog.

/// The application icon (drafting compass, option 5): installed in the icon theme by the packages and compiled into the
/// binary (`data/icons/scalable/apps`), so it is also found with `cargo run`.
pub const ICON_NAME: &str = "io.github.Wyrmaster.Daidalos";
pub const APP_NAME: &str = "Daidalos";
pub const AUTHOR: &str = "Stefan Pichler";
pub const WEBSITE: &str = "https://github.com/Wyrmaster/Daidalos";
pub const ISSUE_URL: &str = "https://github.com/Wyrmaster/Daidalos/issues";

/// The version shown to the user: `major.minor.patch` from the git tag at build time (never the build number).
pub const fn app_version() -> &'static str {
  env!("DAIDALOS_VERSION")
}

/// True for `major.minor.patch` with an optional `-dev` suffix.
pub fn is_plain_version(version: &str) -> bool {
  let core = version.strip_suffix("-dev").unwrap_or(version);
  let parts: Vec<&str> = core.split('.').collect();
  parts.len() == 3
    && parts
      .iter()
      .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Builds the about dialog; the caller presents it over the main window.
pub fn build() -> adw::AboutDialog {
  let dialog = adw::AboutDialog::new();
  dialog.set_application_name(APP_NAME);
  dialog.set_application_icon(ICON_NAME);
  dialog.set_version(app_version());
  dialog.set_developer_name(AUTHOR);
  dialog.set_developers(&[AUTHOR]);
  dialog.set_license_type(gtk::License::MitX11);
  dialog.set_website(WEBSITE);
  dialog.set_issue_url(ISSUE_URL);
  dialog.set_comments("Parametric 3D modeling for 3D-printable parts.");
  dialog.set_copyright("Copyright © Stefan Pichler");
  dialog
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn built_version_is_major_minor_patch() {
    assert!(is_plain_version(app_version()), "{}", app_version());
  }

  #[test]
  fn version_check_rejects_build_numbers_and_junk() {
    assert!(is_plain_version("1.2.3"));
    assert!(is_plain_version("0.0.0-dev"));
    assert!(!is_plain_version("1.2.3.4"));
    assert!(!is_plain_version("1.2"));
    assert!(!is_plain_version("1.x.3"));
    assert!(!is_plain_version(""));
  }
}
