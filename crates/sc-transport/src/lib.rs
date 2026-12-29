//! Local HTTP between a daemon and its CLI.
//!
//! The default build resolves an [`Endpoint`], computes an instance root, and
//! sends JSON `GET` and `POST` requests with [`Client`]. The `server` feature
//! adds [`bind`], which returns a [`Listener`] that `axum::serve` accepts.
//!
//! This crate reports transport facts. It does not start a daemon, retry for
//! readiness, or know application envelopes.
//!
//! # Examples
//!
//! ```
//! use sc_transport::{resolve_endpoint, AppName, Endpoint, TransportConfig};
//!
//! # fn main() -> Result<(), sc_error::Error> {
//! let app = AppName::new("my-app")?;
//! let mut config = TransportConfig::default();
//! config.instance_root = Some(std::env::temp_dir());
//! let endpoint = resolve_endpoint(
//!     &app,
//!     Some(std::ffi::OsStr::new("tcp:127.0.0.1:9")),
//!     None,
//!     &config,
//! )?;
//! assert_eq!(endpoint, "tcp:127.0.0.1:9".parse::<Endpoint>()?);
//! # Ok(())
//! # }
//! ```

#![deny(unsafe_code)]
#![cfg_attr(feature = "server", doc = include_str!("../README.md"))]

mod app_name;
mod client;
pub mod codes;
mod config;
mod constants;
mod endpoint;
mod error;
mod resolve;

#[cfg(feature = "server")]
mod server;

#[doc(inline)]
pub use app_name::AppName;
#[doc(inline)]
pub use client::Client;
pub use codes::TransportError;
#[doc(inline)]
pub use config::TransportConfig;
#[doc(inline)]
pub use constants::HANDLER_TIMEOUT;
#[doc(inline)]
pub use endpoint::Endpoint;
#[doc(inline)]
pub use error::{TransportCause, cause_text};
#[doc(inline)]
pub use resolve::{instance_root, resolve_endpoint, resolve_endpoint_from_env};

#[cfg(feature = "server")]
#[doc(inline)]
pub use server::{Listener, bind};
