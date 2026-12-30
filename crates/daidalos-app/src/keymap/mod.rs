//! Editable shortcuts (FR-23). `table.rs` lists every shortcut with its default and where it works, `chord.rs` is a key
//! combination without GTK, `map.rs` the table with the owner's changes and the clash rules, `live.rs` the map in force
//! that the places read from, `apply.rs` the GTK side (application accelerators, key controllers, the settings key) and
//! `capture.rs` the translation of a key press into a combination.

pub mod apply;
pub mod capture;
pub mod chord;
pub mod live;
pub mod map;
pub mod table;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_attack;
