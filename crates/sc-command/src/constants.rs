//! Envelope version and MCP application metadata.

#[cfg(feature = "server")]
pub(crate) const MCP_APP_EXTENSION: &str = "io.modelcontextprotocol/ui";

/// Envelope contract version written by constructors in this crate.
///
/// Deserialization keeps the version string from the input instead of
/// replacing it with this constant.
pub const ENVELOPE_VERSION: &str = "1";

#[cfg(feature = "schema")]
pub(crate) const ENVELOPE_KEYS: [&str; 4] = ["version", "ok", "data", "error"];

#[cfg(feature = "server")]
pub(crate) const SERIALIZATION_FAILURE_BODY: &[u8] = br#"{"version":"1","ok":false,"data":null,"error":{"schema":"sc-error/1","code":"ENVELOPE.SERIALIZATION","class":"INTERNAL","severity":"error","message":"the response payload could not be serialized to JSON","details":{},"hints":["Return a payload that serializes to JSON."],"cause":[]}}"#;
