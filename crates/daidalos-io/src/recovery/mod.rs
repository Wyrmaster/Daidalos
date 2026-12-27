//! Autosave and recovery after a crash (AC-6.5).
//!
//! The application keeps an [`Autosaver`] per open document and calls [`Autosaver::tick`] on a timer. The copies
//! are ordinary project files in a private directory ([`default_recovery_dir`], `$XDG_STATE_HOME/daidalos/recovery`),
//! so they go through the same writer (atomic) and the same limited reader as every project. On the next start
//! [`find_recoverable`] lists the copies of sessions that are gone; [`recover`] reads one and [`delete_recovery`]
//! throws it away. See the crate README for the details.

mod autosave;
mod dir;
mod error;
mod meta;
mod names;
mod scan;
mod session;

pub use autosave::{AutosaveConfig, Autosaver, TickOutcome};
pub use dir::{default_recovery_dir, recovery_dir_in};
pub use error::RecoveryError;
pub use scan::{MAX_LISTED, MAX_SCANNED_ENTRIES, RecoverableFile, delete_recovery, find_recoverable, recover};
