//! Configuration constants.

use crate::standard::Slot;

pub(crate) const SLOTS: [Slot; 7] = [
    Slot::Defaults,
    Slot::System,
    Slot::User,
    Slot::Project,
    Slot::Local,
    Slot::Env,
    Slot::Flags,
];

// Reuse REQ-CFG-0012 item 9's 64-level nesting figure for constructed paths.
// The walk is iterative, but Value cloning and dropping still recurse.
pub(crate) const MAX_NESTING_DEPTH: usize = 64;

/// Maximum application-name length in UTF-8 bytes.
pub(crate) const MAX_APP_NAME_BYTES: usize = 64;

// Alias uses are a distinct YAML budget from nesting depth.
#[cfg(feature = "yaml")]
pub(crate) const MAX_YAML_ALIASES: usize = 64;
