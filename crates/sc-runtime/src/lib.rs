//! Assembles one daemon: instance lock, project stores, one router, and an ordered listener set.
//!
//! The application loads configuration before [`Daemon::builder`]. This crate
//! does not read a config file and does not depend on `sc-config`.
//! [`Daemon::builder`] borrows [`sc_transport::AppName`]. There is no
//! `sc_runtime::AppName`.
//!
//! `run` exists only after `stores` and `routes`. `mcp` is optional on that
//! ready state. An optional all-phase `.logger(handle)` replaces the fixed
//! `sc-runtime` Noop; the application owns flushing and shutdown. Endpoint text is resolved before the lock so invalid
//! or duplicate endpoints do not open stores. Signal listeners are registered, and on
//! Windows Ctrl-C and Ctrl-Break are polled, before the lock and before bind. The order after
//! a valid endpoint is signals, lock, stores, routes and optional MCP, then
//! bind. The assembled router applies configured handler and body limits. Shutdown drains in-flight
//! requests up to the configured bound. Project adapters can read the same absolute request
//! deadline as a `std::time::Instant` HTTP extension (also in RMCP HTTP parts). [`DaemonBuilder::run_with_cleanup`] then awaits
//! application background drain while retaining successful stores, the instance
//! lock, and the runtime logger, including on startup errors. Await its future
//! to completion; ordinary future drop cannot perform asynchronous cleanup.
//!
//! # Examples
//!
//! ```no_run
//! use sc_runtime::{Daemon, DaemonConfig};
//! use sc_transport::AppName;
//! use utoipa_axum::router::OpenApiRouter;
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let app = AppName::new("my-app")?;
//! let config = DaemonConfig::default();
//! Daemon::builder(&app, &config)
//!     .stores(|| async { Ok(()) })
//!     .routes(|()| OpenApiRouter::new())
//!     .run()
//!     .await?;
//! # Ok(())
//! # }
//! ```

#![deny(unsafe_code)]

mod builder;
mod config;
mod constants;
mod error;
mod lock;
mod mcp_input;
mod router;
mod shutdown;

#[doc(inline)]
pub use builder::{Daemon, DaemonBuilder};
#[doc(inline)]
pub use config::{DaemonConfig, ServeLimits};
#[doc(inline)]
pub use error::{RuntimeError, RuntimeErrorKind};
#[doc(inline)]
pub use mcp_input::mcp_request_body;

#[cfg(feature = "test-util")]
pub mod testing;

#[doc(hidden)]
pub use builder::{NeedRoutes, NeedStores, Ready};

#[cfg(all(test, feature = "test-util"))]
mod tests;
