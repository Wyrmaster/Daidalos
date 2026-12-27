//! The constraint tools of sketch mode (T-36, pure): which constraints exist as tools (`kind.rs`), how the picked
//! entities become constraints and what is wrong when they do not (`plan.rs`), the names of entities and constraints for
//! messages (`describe.rs`), and adding constraints to the working sketch with the redundancy and conflict check
//! (`apply.rs`).

pub mod apply;
pub mod describe;
pub mod kind;
pub mod plan;

#[cfg(test)]
mod tests;
