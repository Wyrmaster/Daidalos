//! The tool framework (T-34).
//!
//! A tool is a state machine (`tool.rs`: `Tool`, `ToolState`, `ToolHost`, `ToolController`). It receives events
//! (`event.rs`), draws over the viewport (`overlay.rs`), and changes the document by handing the host a `Command`
//! (`command.rs`), which the session executes as one undo step. Tools are registered with an id, a label, an icon, an
//! accelerator and an enabled predicate (`registry.rs`, `builtin.rs`). `feature.rs` is the tool behind feature dialogs
//! (`crate::forms`). Everything in this list is GTK-free and unit tested; the GTK side is `ui.rs` (actions, the Create
//! menu, input controllers, hint line, toasts, the overlay painter) and `host.rs` (the `ToolHost` of the application).

pub mod bar_state;
pub mod builtin;
pub mod command;
pub mod context_menu;
pub mod edit_bar;
pub mod event;
pub mod failure;
pub mod feature;
pub mod gate;
pub mod glyph;
pub mod host;
pub mod overlay;
pub mod paint;
pub mod registry;
pub mod tool;
pub mod ui;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bar_attack;
