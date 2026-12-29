//! The manual part of the smoke run (T-56): F1 and `app.help` open the manual window, every page is drawn (with its
//! images), a tool is found by typing its name, links and history work, the window is shown again at the page it was left
//! on, and the footer names version, author and licence. The window is not modal, so no dialog blocks the run.

use crate::manual::data;
use crate::manual::nav::Location;
use crate::manual::window::ManualWindow;
use crate::smoke::{Report, sleep};
use crate::smoke_panels::wait_for;
use crate::window::Shell;
use adw::prelude::*;
use gtk::gio::prelude::ActionGroupExt;
use std::rc::Rc;

/// `root` and everything below it.
fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
  let mut all = vec![root.clone()];
  let mut child = root.first_child();
  while let Some(widget) = child {
    all.extend(descendants(&widget));
    child = widget.next_sibling();
  }
  all
}

fn labels_of(root: &gtk::Widget) -> Vec<String> {
  descendants(root)
    .iter()
    .filter_map(|widget| {
      widget
        .downcast_ref::<gtk::Label>()
        .map(|label| label.text().to_string())
    })
    .collect()
}

/// The pictures below `root` with their alternative text.
fn pictures_of(root: &gtk::Widget) -> Vec<String> {
  descendants(root)
    .iter()
    .filter_map(|widget| widget.downcast_ref::<gtk::Picture>())
    .map(|picture| {
      picture
        .alternative_text()
        .map(|text| text.to_string())
        .unwrap_or_default()
    })
    .collect()
}

fn open_with_action(shell: &Shell) {
  if let Some(app) = shell.window.application() {
    ActionGroupExt::activate_action(&app, "help", None);
  }
}

fn check_open(shell: &Shell, report: &Report) -> Option<Rc<ManualWindow>> {
  let app = shell.window.application()?;
  let wanted = gtk::accelerator_parse("F1");
  let accelerated = app
    .accels_for_action("app.help")
    .iter()
    .map(|accel| gtk::accelerator_parse(accel.as_str()))
    .collect::<Vec<_>>()
    == [wanted];
  open_with_action(shell);
  let manual = shell.manual.open()?;
  let mut report = report.borrow_mut();
  report.check("manual: F1 is the accelerator of Help", accelerated);
  report.check(
    "manual: the Help action opens its own window that is not modal",
    manual.window.is_visible() && !manual.window.is_modal(),
  );
  report.check(
    "manual: the window opens at the index page",
    manual.current() == Location::page(data::START),
  );
  Some(manual)
}

fn check_pages(manual: &Rc<ManualWindow>, report: &Report) {
  let mut broken = Vec::new();
  for name in data::page_names() {
    manual.go(Location::page(name));
    let widget = manual.page_widget();
    let labels = widget.as_ref().map(labels_of).unwrap_or_default();
    let pictures = widget.as_ref().map(pictures_of).unwrap_or_default();
    let missing = labels.iter().any(|text| text.starts_with("[image not found"));
    let wanted = data::page(name).map_or(0, |text| text.matches("](images/").count());
    if labels.is_empty() || missing || pictures.len() != wanted || pictures.iter().any(String::is_empty) {
      broken.push(name);
    }
  }
  if !broken.is_empty() {
    eprintln!("manual: pages that are not drawn completely: {broken:?}");
  }
  report.borrow_mut().check(
    "manual: every page is drawn with all its images and their alt text",
    broken.is_empty(),
  );
}

async fn check_search_and_links(manual: &Rc<ManualWindow>, report: &Report) {
  let all = manual.listed_titles().len();
  // The search entry reports a change after a short delay, as a person typing would see it.
  manual.search_for("fillet");
  let filtered = wait_for(|| manual.listed_titles().len() < all).await;
  let found = manual.listed_titles();
  report.borrow_mut().check(
    "manual: typing a tool's name narrows the contents to it",
    filtered
      && found.iter().any(|title| title == "Fillet")
      && found.iter().all(|title| title.to_lowercase().contains("fillet")),
  );
  manual.search_for("");
  let whole = wait_for(|| manual.listed_titles().len() == all).await;
  report
    .borrow_mut()
    .check("manual: clearing the search lists the whole contents again", whole);
  manual.go(Location::page(data::START));
  manual.follow("getting-started.md");
  let moved = wait_for(|| manual.current().page == "getting-started.md").await;
  report
    .borrow_mut()
    .check("manual: an internal link opens its page", moved);
  manual.step(false);
  let back = manual.current().page == data::START && manual.can_step().1;
  manual.step(true);
  let forward = manual.current().page == "getting-started.md" && !manual.can_step().1;
  report
    .borrow_mut()
    .check("manual: back and forward walk the history", back && forward);
}

async fn check_anchor(manual: &Rc<ManualWindow>, report: &Report) {
  manual.go(Location {
    page: "tool-reference.md".into(),
    anchor: Some("export".into()),
  });
  let scrolled = wait_for(|| manual.scroll_position() > 0.0).await;
  let fits = manual.scroller_range() <= 0.0;
  report
    .borrow_mut()
    .check("manual: a link to a heading scrolls the page to it", scrolled || fits);
}

fn check_footer(manual: &Rc<ManualWindow>, report: &Report) {
  let labels = labels_of(manual.window.upcast_ref());
  let version = crate::about::app_version();
  let footer = labels
    .iter()
    .any(|text| text.contains(version) && text.contains(crate::about::AUTHOR) && text.contains("MIT"));
  report.borrow_mut().check(
    "manual: the footer names the version without build number, the author and the MIT licence",
    footer && crate::about::is_plain_version(version),
  );
}

async fn check_reopen(shell: &Shell, manual: &Rc<ManualWindow>, report: &Report) {
  manual.go(Location::page("shortcuts.md"));
  manual.window.close();
  sleep(200).await;
  let hidden = !manual.window.is_visible();
  open_with_action(shell);
  let again = shell.manual.open();
  let same = again
    .as_ref()
    .is_some_and(|again| Rc::ptr_eq(again, manual) && again.window.is_visible());
  let remembered = shell.manual.remembered_page() == "shortcuts.md";
  report.borrow_mut().check(
    "manual: closing hides the window and Help shows it again at the last page, which is remembered",
    hidden && same && remembered && manual.current().page == "shortcuts.md",
  );
}

/// A long page scrolls and its last heading can be reached (the page layout reports sizes GTK accepts, see T-60..T-63).
async fn check_long_page(manual: &Rc<ManualWindow>, report: &Report) {
  manual.go(Location {
    page: "tool-reference.md".into(),
    anchor: Some("import".into()),
  });
  let scrolled = wait_for(|| manual.scroll_position() > 0.0).await;
  let reached = wait_for(|| manual.heading_visible("import")).await;
  report.borrow_mut().check(
    "manual: the longest page scrolls and its last heading is reachable",
    scrolled && reached && manual.scroller_range() > 0.0,
  );
}

pub async fn run(shell: &Shell, report: &Report) {
  let Some(manual) = check_open(shell, report) else {
    report
      .borrow_mut()
      .check("manual: the Help action opens the window", false);
    return;
  };
  check_pages(&manual, report);
  check_search_and_links(&manual, report).await;
  check_anchor(&manual, report).await;
  check_long_page(&manual, report).await;
  check_footer(&manual, report);
  check_reopen(shell, &manual, report).await;
  manual.window.close();
}
