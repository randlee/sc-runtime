use std::fmt;

use crate::SqlValue;
use crate::blocking::error::SqliteWriterError;

/// The writer connection, usable only on the writer thread.
///
/// `WriterConn` is not `Sync`. A `transaction` body is the only caller.
/// [`Self::execute`] does not return rows. `SELECT`, `INSERT ... RETURNING`,
/// and `SELECT last_insert_rowid()` are unsupported. Supply the primary key
/// in the bound parameters, and read committed rows from a separate connection
/// after [`crate::blocking::SqliteWriter::transaction`] returns.
pub struct WriterConn<'a> {
    connection: &'a rusqlite::Connection,
    aborted: Option<SqliteWriterError>,
}

impl<'a> WriterConn<'a> {
    /// Builds a connection handle for the duration of one transaction body.
    pub(crate) fn new(connection: &'a rusqlite::Connection) -> Self {
        Self {
            connection,
            aborted: None,
        }
    }

    /// Runs one statement on the writer connection.
    ///
    /// `params` bind in order as `?1`, `?2`, and so on. The returned count is
    /// the number of rows the statement changed.
    ///
    /// # Errors
    ///
    /// Returns [`SqliteWriterError::Sqlite`] when rusqlite rejects the statement.
    pub fn execute(&mut self, sql: &str, params: &[SqlValue]) -> Result<u64, SqliteWriterError> {
        if let Some(error) = &self.aborted {
            return Err(error.share());
        }
        let result = crate::batch::execute_sql(self.connection, sql, params);
        if self.connection.is_autocommit() {
            self.aborted = result.as_ref().err().map(SqliteWriterError::share);
        }
        result
    }
}

impl fmt::Debug for WriterConn<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("WriterConn").finish_non_exhaustive()
    }
}
