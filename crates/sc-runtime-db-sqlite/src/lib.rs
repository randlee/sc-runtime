//! Typed SQLite storage: one writer and read-only file workers.
#[cfg(any(feature = "async", feature = "blocking"))]
mod batch;
mod constants;
#[cfg(any(feature = "async", feature = "blocking"))]
mod core;
mod options;
#[cfg(any(feature = "async", feature = "blocking"))]
mod reader_pool;
#[cfg(any(feature = "async", feature = "blocking"))]
mod reply;
#[cfg(any(feature = "async", feature = "blocking"))]
mod schema;
#[cfg(feature = "async")]
mod transaction;
#[cfg(any(feature = "async", feature = "blocking"))]
mod writer;

#[cfg(feature = "async")]
pub mod async_impl;
#[cfg(feature = "blocking")]
pub mod blocking;
#[cfg(all(feature = "async", not(feature = "blocking")))]
mod blocking;

#[cfg(all(test, feature = "blocking"))]
use blocking::SqliteWriter;
#[cfg(any(feature = "blocking", all(test, feature = "async")))]
pub(crate) use blocking::WriterConn;
#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) use blocking::{SqlValue, SqliteWriterError};
pub use constants::{BATCH_TIME_BUDGET, CHANNEL_CAPACITY, SHUTDOWN_JOIN, WRITE_DEADLINE};
pub use options::SqliteOpenOptions;
#[cfg(all(test, feature = "blocking"))]
mod tests;

#[cfg(all(feature = "async", feature = "blocking"))]
impl async_impl::SqliteDatabase {
    /// Raw requests share this database's existing writer actor.
    pub fn writer(&self) -> blocking::SqliteWriter {
        blocking::SqliteWriter::from_shared(std::sync::Arc::clone(&self.core.writer))
    }
}
#[cfg(all(test, any(feature = "async", feature = "blocking")))]
mod test_rows;
#[cfg(all(test, feature = "async", feature = "blocking"))]
fn test_blocking(database: &async_impl::SqliteDatabase) -> blocking::SqliteDatabase {
    blocking::SqliteDatabase {
        core: std::sync::Arc::clone(&database.core),
    }
}
