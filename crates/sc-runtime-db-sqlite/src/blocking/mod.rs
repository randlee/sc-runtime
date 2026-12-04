//! Native blocking API, independent of any Tokio runtime.
#[cfg(any(feature = "blocking", all(test, feature = "async")))]
mod conn;
#[cfg(feature = "blocking")]
mod database;
pub(crate) mod error;
#[cfg(feature = "blocking")]
mod schema;
#[cfg(feature = "blocking")]
mod submit;
#[cfg(feature = "blocking")]
mod writer;
#[cfg(any(feature = "blocking", all(test, feature = "async")))]
pub use conn::WriterConn;
#[cfg(feature = "blocking")]
pub use database::SqliteDatabase;
pub use error::SqliteWriterError;
pub use rusqlite::types::Value as SqlValue;
#[cfg(feature = "blocking")]
pub use writer::SqliteWriter;
#[cfg(all(test, feature = "blocking"))]
mod tests;
