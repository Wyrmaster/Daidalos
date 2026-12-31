//! Feature forms (T-34): the framework for dialogs that live in the properties panel with a live preview.
//!
//! - `expr.rs`: the check behind every numeric field (an expression, shown with its value or its problem).
//! - `field.rs`: field descriptors and values. `editor.rs`: the `StepEditor` trait a feature implements.
//! - `session.rs`: `FormSession`, the state of an open form (checks, dirty state, preview scheduling, the command).
//! - `preview.rs`: the debounced preview rebuild on a scratch copy of the document.
//! - `profiles.rs`: the profiles of the sketches, for the profile picker.
//! - `extrude.rs`, `revolve.rs`, `sweep.rs`, `loft.rs`, `combine.rs`: the feature dialogs of T-38 (`extrude.rs` is the
//!   reference implementation of a `StepEditor`); `operation.rs` is what four of them share, `candidates.rs` the lists
//!   their pickers offer, `overlays.rs` what they draw in the viewport.
//! - `widgets.rs`: the GTK rendering of a form (libadwaita rows).

pub mod before;
pub mod candidates;
pub mod capture;
pub mod chain;
pub mod combine;
pub mod construct;
pub mod draft;
pub mod dressup;
pub mod editor;
pub mod expr;
pub mod extrude;
pub mod field;
pub mod handle_geometry;
pub mod handles;
pub mod helpers;
pub mod hole;
pub mod loft;
pub mod mirror;
pub mod operation;
pub mod overlays;
pub mod pattern;
pub mod picker;
pub mod pickset;
pub mod preview;
pub mod profiles;
pub mod revolve;
pub mod route;
pub mod session;
pub mod shell;
pub mod sweep;
pub mod transform;
pub mod widgets;

#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_before;
#[cfg(test)]
mod tests_features;
#[cfg(test)]
mod tests_groups;
#[cfg(test)]
mod tests_handles;
#[cfg(test)]
mod tests_handles_attack;
#[cfg(test)]
mod tests_handles_drags;
#[cfg(test)]
mod tests_modify;
#[cfg(test)]
mod tests_origin_fields;
#[cfg(test)]
mod tests_picks;
#[cfg(test)]
mod tests_transform;
#[cfg(test)]
mod tests_tutorial;
