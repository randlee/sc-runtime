//! Script endpoints: Monty and Python scripts served as typed operations.
//!
//! A consumer implements [`ScriptHost`] (stores, config, logging), describes
//! each endpoint with a [`ScriptEndpoint`], registers it on a
//! [`ScriptRuntime`] and calls the returned [`ScriptHandle`] from an op handler.
//! The runtime enforces the endpoint's access mode and config level, times each
//! call, caps concurrency, applies a timeout, cancels on drop, hot-reloads by
//! content hash and shuts down cleanly. [`testing`] provides an in-memory host
//! and a shared case table for endpoint tests.
//!
//! sc-script depends on no transport and no config crate: the caller passes the
//! maximum call timeout at registration and config writes are handed to the
//! consumer's host.
//!
//! # Examples
//! ```
//! use sc_command::{AccessMode, OpName};
//! use sc_script::{Script, ScriptEndpoint};
//!
//! const NAME: OpName = match OpName::new("widget.list") {
//!     Some(name) => name,
//!     None => panic!("invalid op name"),
//! };
//! let endpoint: ScriptEndpoint<(), Vec<String>> =
//!     ScriptEndpoint::new(NAME, Script::monty("scripts/widget_list.py"));
//! // Without an explicit mode an endpoint is read-only.
//! assert_eq!(endpoint.access_mode(), AccessMode::ReadOnly);
//! ```
#![forbid(unsafe_code)]

mod endpoint;
mod error;
mod host;
mod monty;
pub mod python;
pub mod testing;

pub use endpoint::{
    DEFAULT_CONCURRENCY, DEFAULT_TIMEOUT, EngineCall, RuntimeBuilder, Script, ScriptEndpoint,
    ScriptEngine, ScriptHandle, ScriptKind, ScriptRuntime, ScriptSource, Timing,
};
pub use error::ScriptError;
pub use host::{
    CallContext, CallInfo, ConfigAccess, ConfigEntry, GuardedHost, METHODS, ReadOp, ReadReply, Row,
    ScriptHost, Step, StepOutcome, log_event,
};
pub use monty::MontyEngine;
