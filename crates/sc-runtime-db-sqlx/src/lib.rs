//! SQLx adapters over application-owned pools.
//!
//! Tables remain the application's responsibility. Text primary or unique keys
//! must use a bytewise, no-padding uniqueness collation, so the database can
//! store keys that differ by case or trailing spaces as distinct values.
#[macro_use]
mod adapter;
mod common;
#[cfg(feature = "mysql")]
mod mysql;
#[cfg(feature = "postgres")]
mod postgres;
#[cfg(feature = "mysql")]
pub use mysql::{MySqlStore, MySqlTx};
#[cfg(feature = "postgres")]
pub use postgres::{PostgresStore, PostgresTx};
