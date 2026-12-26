#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

mod endpoint;
mod error;
pub mod monty;
#[cfg(feature = "python")]
pub mod python;

pub use endpoint::{DEFAULT_TIMEOUT, Script, ScriptEndpoint};
pub use error::ScriptError;
#[cfg(feature = "python")]
pub use pyo3;
