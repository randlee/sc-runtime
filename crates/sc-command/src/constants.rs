//! Fixed envelope protocol data and server recovery text.

use crate::ErrorKind;

/// Detail key that carries a not-recoverable justification on the wire.
pub(crate) const JUSTIFICATION_KEY: &str = "justification";

pub(crate) const ALL_KINDS: &[ErrorKind] = &[
    ErrorKind::InvalidInput,
    ErrorKind::NotFound,
    ErrorKind::Conflict,
    ErrorKind::Unavailable,
    ErrorKind::Internal,
];

/// Envelope contract version written by constructors in this crate.
///
/// Deserialization keeps the version string from the input instead of
/// replacing it with this constant.
pub const ENVELOPE_VERSION: &str = "1";

/// Stable code for an envelope whose `ok` flag disagrees with `data` or
/// `error`, or whose object is missing a required key.
pub const DISCRIMINANT_CODE: &str = "ENVELOPE.DISCRIMINANT";

/// Stable code for a payload whose `Serialize` implementation fails.
pub const SERIALIZATION_CODE: &str = "ENVELOPE.SERIALIZATION";

#[cfg(feature = "server")]
/// Wire `suggested_action` for [`SERIALIZATION_CODE`].
///
/// The static fallback body uses this same sentence so a second
/// serialization failure still tells the caller what to do.
pub(crate) const SERIALIZATION_RECOVERY: &str = "Return a payload that serializes to JSON. The HTTP edge responds 500 with this code and does not panic. The MCP edge returns rmcp ErrorData internal error carrying this code and does not panic.";
