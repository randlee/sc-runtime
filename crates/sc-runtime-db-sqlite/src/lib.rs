//! SQLite substrate copied from atm-core at 08db61f4.
#![cfg(any(feature = "async", feature = "sync"))]
mod batch;
mod constants;
mod doctor;
mod error;
mod observability;
mod read_lane_error;
mod reader_pool;
mod shared_db;
mod shared_db_reader_lanes;
mod shared_db_support;
#[cfg(feature = "sync")]
mod snapshot_read;
#[cfg(any(test, feature = "test-util"))]
mod test_util;
mod writer;
pub use observability::{
    SqliteObservability, SqliteObservabilityEvent, SqliteObservabilityOutcome,
};
pub(crate) use read_lane_error::ReadLaneError;
pub use reader_pool::{
    ReaderLaneMetricsSnapshot, ReaderLanesMetricsSnapshot, SharedReadPoolConfig,
};
mod reader_metrics_access;
pub(crate) use rusqlite::types::Value as SqlValue;
pub use shared_db_reader_lanes::SharedDb;
#[cfg(not(feature = "test-util"))]
const SQLITE_WRITER_REPLY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
#[cfg(feature = "test-util")]
use test_util::HANG_GUARD as SQLITE_WRITER_REPLY_TIMEOUT;
const SERVER_REQUEST_BUDGET: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(all(test, feature = "async"))]
mod test_rows;

mod reply;
mod transaction;

mod ports;
mod sql;
#[cfg(feature = "async")]
pub use ports::asynchronous::SqliteTx;
#[cfg(feature = "sync")]
pub use ports::sync;
#[cfg(all(feature = "sync", not(feature = "async")))]
pub use sc_storage::sync::{SqlReader, SqlWriter};
#[cfg(feature = "async")]
pub use sc_storage::{SqlReader, SqlWriter};
#[cfg(all(feature = "sync", not(feature = "async")))]
pub use sync::SqliteTx;
