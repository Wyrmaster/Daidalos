//! Header bar: file buttons, undo/redo, panel toggles and the main menu.

use adw::prelude::*;
use gtk::gio;

/// Tooltip text with the accelerators the application has registered for `action`.
fn tooltip(app: &adw::Application, title: &str, action: &str) -> String {
  let labels: Vec<String> = app
    .accels_for_action(action)
    .iter()
    .filter_map(|accel| gtk::accelerator_parse(accel.as_str()))
    .map(|(key, modifiers)| gtk::accelerator_get_label(key, modifiers).to_string())
    .collect();
  if labels.is_empty() {
    title.to_string()
  } else {
    format!("{title} ({})", labels.join(", "))
  }
}

fn describe(
  button: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>),
  app: &adw::Application,
  title: &str,
  action: &str,
) {
  button.set_tooltip_text(Some(&tooltip(app, title, action)));
  button.update_property(&[gtk::accessible::Property::Label(title)]);
  // The tooltip names the keys in force, so it is written again when the owner changes them.
  let (weak, weak_app) = (button.downgrade(), app.downgrade());
  let (title, action) = (title.to_string(), action.to_string());
  crate::keymap::live::on_change(move || {
    let (Some(button), Some(app)) = (weak.upgrade(), weak_app.upgrade()) else {
      return false;
    };
    button.set_tooltip_text(Some(&tooltip(&app, &title, &action)));
    true
  });
}

fn icon_button(app: &adw::Application, icon: &str, title: &str, action: &str) -> gtk::Button {
  let button = gtk::Button::from_icon_name(icon);
  button.set_action_name(Some(action));
  describe(&button, app, title, action);
  button
}

fn panel_toggle(app: &adw::Application, icon: &str, title: &str, action: &str) -> gtk::ToggleButton {
  let button = gtk::ToggleButton::new();
  button.set_icon_name(icon);
  button.set_action_name(Some(action));
  describe(&button, app, title, action);
  button
}

fn main_menu() -> gio::Menu {
  let menu = gio::Menu::new();
  let general = gio::Menu::new();
  general.append(Some("Save _As…"), Some("win.save-as"));
  general.append(Some("_Import…"), Some("win.import"));
  general.append(Some("_Export…"), Some("win.export"));
  general.append(Some("_Settings"), Some("win.settings"));
  general.append(Some("_Keyboard Shortcuts"), Some("app.shortcuts"));
  general.append(Some("_Help"), Some("app.help"));
  menu.append_section(None, &general);
  let app = gio::Menu::new();
  app.append(Some("_About Daidalos"), Some("app.about"));
  app.append(Some("_Quit"), Some("app.quit"));
  menu.append_section(None, &app);
  menu
}

fn view_menu_button() -> gtk::MenuButton {
  let button = gtk::MenuButton::new();
  button.set_icon_name("view-reveal-symbolic");
  button.set_tooltip_text(Some("View"));
  button.update_property(&[gtk::accessible::Property::Label("View")]);
  button.set_menu_model(Some(&crate::viewport::actions::view_menu()));
  button
}

fn recent_button(recent: &gio::Menu) -> gtk::MenuButton {
  let button = gtk::MenuButton::new();
  button.set_icon_name("document-open-recent-symbolic");
  button.set_tooltip_text(Some("Recent Projects"));
  button.update_property(&[gtk::accessible::Property::Label("Recent Projects")]);
  button.set_menu_model(Some(recent));
  button
}

fn create_menu_button(menu: &gio::Menu) -> gtk::MenuButton {
  let button = gtk::MenuButton::new();
  button.set_icon_name("list-add-symbolic");
  button.set_tooltip_text(Some("Create/Edit"));
  button.update_property(&[gtk::accessible::Property::Label("Create/Edit")]);
  button.set_menu_model(Some(menu));
  button
}

/// Builds the header bar. Buttons only reference actions (`win.*`, `app.*`), the window defines them.
pub fn build(app: &adw::Application, create: &gio::Menu, recent: &gio::Menu) -> adw::HeaderBar {
  let header = adw::HeaderBar::new();
  header.set_title_widget(Some(&adw::WindowTitle::new(crate::about::APP_NAME, "")));

  header.pack_start(&panel_toggle(
    app,
    "sidebar-show-symbolic",
    "Browser",
    "win.toggle-browser",
  ));
  header.pack_start(&icon_button(app, "document-new-symbolic", "New", "win.new"));
  header.pack_start(&icon_button(app, "document-open-symbolic", "Open", "win.open"));
  header.pack_start(&recent_button(recent));
  header.pack_start(&icon_button(app, "document-save-symbolic", "Save", "win.save"));
  header.pack_start(&icon_button(app, "edit-undo-symbolic", "Undo", "win.undo"));
  header.pack_start(&icon_button(app, "edit-redo-symbolic", "Redo", "win.redo"));

  let menu = gtk::MenuButton::new();
  menu.set_icon_name("open-menu-symbolic");
  menu.set_tooltip_text(Some("Main Menu"));
  menu.update_property(&[gtk::accessible::Property::Label("Main Menu")]);
  menu.set_primary(true);
  menu.set_menu_model(Some(&main_menu()));
  header.pack_end(&menu);
  header.pack_end(&panel_toggle(
    app,
    "sidebar-show-right-symbolic",
    "Properties",
    "win.toggle-properties",
  ));
  header.pack_end(&view_menu_button());
  header.pack_end(&create_menu_button(create));
  header.pack_end(&icon_button(
    app,
    "accessories-calculator-symbolic",
    "Parameters",
    "win.parameters",
  ));
  header.pack_end(&panel_toggle(
    app,
    "daidalos-measure-symbolic",
    "Measure",
    "win.measure",
  ));
  header
}
