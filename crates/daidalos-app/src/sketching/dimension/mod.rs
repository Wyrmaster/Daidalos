//! Dimensions in sketch mode (T-36, pure): which dimension the picked entities make (`plan.rs`), where its lines and label
//! are (`layout.rs`), the overlay items (`items.rs`) and the tool's state machine with the inline expression entry
//! (`flow.rs`).

pub mod flow;
pub mod items;
pub mod layout;
pub mod plan;

#[cfg(test)]
mod tests;
