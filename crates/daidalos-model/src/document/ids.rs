//! Identifiers. They are never reused inside a document, so a stored id is valid or unknown, never a different thing.

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
  ($(#[$doc:meta])* $name:ident) => {
    $(#[$doc])*
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(transparent)]
    pub struct $name(pub u64);

    impl fmt::Display for $name {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
      }
    }
  };
}

id_type!(
  /// Identifies a step of the timeline.
  StepId
);
id_type!(
  /// Identifies a body.
  BodyId
);
id_type!(
  /// Identifies a group of the browser.
  GroupId
);
