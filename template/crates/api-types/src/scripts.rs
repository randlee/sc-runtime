//! Shared request and response types for the script endpoint examples.

use serde::{Deserialize, Serialize};
#[cfg(feature = "schema")]
use utoipa::ToSchema;

/// Name of the Python script example operation.
pub const SCRIPT_PYTHON_EXAMPLE: sc_command::OpName =
    sc_command::OpName::new("script.python_example").unwrap();
/// Name of the Monty script example operation.
pub const SCRIPT_MONTY_EXAMPLE: sc_command::OpName =
    sc_command::OpName::new("script.monty_example").unwrap();

/// Input to a script example.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct ScriptExampleReq {
    /// Name used in the greeting.
    #[cfg_attr(feature = "cli", arg(long))]
    pub name: String,
}

/// Result of a script example.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct ScriptExampleResp {
    /// Greeting returned by the script.
    pub greeting: String,
    /// Count returned by the script.
    pub count: u64,
}
