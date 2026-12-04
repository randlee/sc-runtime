//! Pooled SQL storage adapters.
#[cfg(feature = "postgres")]
mod error;
#[cfg(feature = "postgres")]
mod pool;
#[cfg(feature = "postgres")]
mod postgres;
#[cfg(feature = "postgres")]
pub use pool::{PostgresDatabase, PostgresOpenOptions};
