//! Lossless sc-ai-cli response envelope and the two server conversions.
//!
//! Default features export [`Envelope`], [`OpError`], and [`ErrorKind`].
//! Feature `server` adds the HTTP response conversion and the sealed MCP
//! conversion. That feature is off by default.
//!
//! The envelope contract version for values this crate creates is
//! [`ENVELOPE_VERSION`] (`"1"`). A value read from JSON keeps the `version`
//! string it arrived with.

#![doc = include_str!("../README.md")]

mod constants;
mod envelope;
mod error;
mod op_name;

#[cfg(feature = "server")]
mod ops;

#[cfg(feature = "server")]
pub mod mcp_app;

pub use op_name::{OpName, op_path, tool_name};
#[cfg(feature = "server")]
pub use ops::{Built, Ops, Surfaces};

#[cfg(feature = "server")]
mod server;

#[doc(inline)]
pub use envelope::Envelope;
#[doc(inline)]
pub use error::{ErrorKind, OpError};

#[cfg(feature = "server")]
#[doc(inline)]
pub use server::{IntoMcp, McpError};

/// Application-owned canonical logging injection without a logging runtime.
pub mod observability;

pub use constants::DUPLICATE_NAME_CODE;
#[doc(inline)]
pub use constants::{CODE_INPUT_INVALID, DISCRIMINANT_CODE, ENVELOPE_VERSION, SERIALIZATION_CODE};
