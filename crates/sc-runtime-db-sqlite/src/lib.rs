//! Rusqlite write actor: one connection, one thread, reply after commit.
//!
//! This crate does not implement a trait shared with sqlx. Template
//! `store-sqlite` does not depend on it.

#![doc = include_str!("../README.md")]

mod batch;
mod conn;
mod constants;
mod error;
mod writer;

#[doc(inline)]
pub use conn::WriterConn;
#[doc(inline)]
pub use constants::{BATCH_TIME_BUDGET, CHANNEL_CAPACITY, SHUTDOWN_JOIN, WRITE_DEADLINE};
#[doc(inline)]
pub use error::SqliteWriterError;
#[doc(inline)]
pub use rusqlite::types::Value as SqlValue;
#[doc(inline)]
pub use writer::SqliteWriter;

#[cfg(test)]
mod tests;
