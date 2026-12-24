/// Whether an operation changes state, published as operation metadata.
///
/// MCP tools carry it as the `readOnlyHint` annotation (`true` for
/// [`AccessMode::ReadOnly`], `false` for [`AccessMode::ReadWrite`]); HTTP
/// operations carry it as the OpenAPI extension `x-access-mode`. An operation
/// registered without a mode publishes neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessMode {
    /// The operation never modifies state.
    ReadOnly,
    /// The operation may modify state.
    ReadWrite,
}

impl AccessMode {
    /// The `x-access-mode` value: `read-only` or `read-write`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::ReadWrite => "read-write",
        }
    }
}
