//! Typed SQLite storage: one writer and read-only file workers.
mod batch;
mod constants;
mod core;
mod options;
mod reader_pool;
mod reply;
mod schema;
#[cfg(feature = "async")]
mod transaction;
mod writer;

#[cfg(feature = "async")]
pub mod async_impl;
#[cfg(feature = "blocking")]
pub mod blocking;
#[cfg(not(feature = "blocking"))]
mod blocking;

#[cfg(all(test, feature = "blocking"))]
use blocking::SqliteWriter;
#[cfg(any(test, feature = "blocking"))]
pub(crate) use blocking::WriterConn;
pub(crate) use blocking::{SqlValue, SqliteWriterError};
pub(crate) use constants::{BATCH_TIME_BUDGET, CHANNEL_CAPACITY, SHUTDOWN_JOIN, WRITE_DEADLINE};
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
#[cfg(test)]
mod test_rows;
#[cfg(all(test, feature = "async", feature = "blocking"))]
fn test_blocking(database: &async_impl::SqliteDatabase) -> blocking::SqliteDatabase {
    blocking::SqliteDatabase {
        core: std::sync::Arc::clone(&database.core),
    }
}
