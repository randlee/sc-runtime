//! SQLite substrate copied from atm-core at 08db61f4.
mod batch;
mod blocking;
mod constants;
mod error;
mod error_catalog;
mod error_codes;
mod observability;
mod read_lane_error;
mod reader_pool;
mod shared_db;
mod shared_db_reader_lanes;
mod shared_db_support;
mod writer;
pub(crate) use blocking::error::SqliteWriterError;
pub(crate) use error::AtmError;
pub(crate) use error_codes::AtmErrorCode;
pub use observability::{
    SqliteObservability, SqliteObservabilityEvent, SqliteObservabilityOutcome,
};
pub(crate) use read_lane_error::ReadLaneError;
pub(crate) use rusqlite::types::Value as SqlValue;
const SQLITE_WRITER_REPLY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const SERVER_REQUEST_BUDGET: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(feature = "async")]
pub mod async_impl;
pub use reader_pool::SharedReadPoolConfig;
pub use shared_db_reader_lanes::SharedDb;
#[cfg(test)]
mod test_rows;

#[cfg(feature = "async")]
mod reply;
#[cfg(feature = "async")]
mod transaction;
