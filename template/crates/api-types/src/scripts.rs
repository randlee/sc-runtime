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

/// Interpreter used by an application script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptKind {
    Monty,
    Python,
}

/// Metadata shared by operation registration, dispatch and CLI help.
#[derive(Debug, Clone, Copy)]
pub struct ScriptSpec {
    pub name: sc_command::OpName,
    pub kind: ScriptKind,
    pub file: &'static str,
    pub access: sc_command::AccessMode,
    pub help: &'static str,
}

pub const MONTY_EXAMPLE: ScriptSpec = ScriptSpec {
    name: SCRIPT_MONTY_EXAMPLE,
    kind: ScriptKind::Monty,
    file: "monty_example.mty",
    access: sc_command::AccessMode::ReadOnly,
    help: "Run the Monty greeting script (read-only)",
};
pub const PYTHON_EXAMPLE: ScriptSpec = ScriptSpec {
    name: SCRIPT_PYTHON_EXAMPLE,
    kind: ScriptKind::Python,
    file: "python_example.py",
    access: sc_command::AccessMode::ReadOnly,
    help: "Run the Python greeting script (read-only)",
};
pub const SCRIPT_EXAMPLES: &[ScriptSpec] = &[MONTY_EXAMPLE, PYTHON_EXAMPLE];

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
