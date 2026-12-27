//! Feature forms (T-34): the framework for dialogs that live in the properties panel with a live preview.
//!
//! - `expr.rs`: the check behind every numeric field (an expression, shown with its value or its problem).
//! - `field.rs`: field descriptors and values. `editor.rs`: the `StepEditor` trait a feature implements.
//! - `session.rs`: `FormSession`, the state of an open form (checks, dirty state, preview scheduling, the command).
//! - `preview.rs`: the debounced preview rebuild on a scratch copy of the document.
//! - `profiles.rs`: the profiles of the sketches, for the profile picker.
//! - `extrude.rs`: the Extrude dialog, the reference implementation of a `StepEditor`.
//! - `widgets.rs`: the GTK rendering of a form (libadwaita rows).

pub mod capture;
pub mod editor;
pub mod expr;
pub mod extrude;
pub mod field;
pub mod preview;
pub mod profiles;
pub mod session;
pub mod widgets;

#[cfg(test)]
mod tests;
