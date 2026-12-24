//! Raw SQL on the transaction handle (REQ-DBSX-0004).
//!
//! Statements run on the open transaction, so one outcome (commit or
//! rollback) applies to raw statements and typed writes made through the same
//! handle. Parameters are bound positionally and never interpolated into the
//! SQL text; the placeholder syntax is the engine's own (`$1` on Postgres,
//! `?` on MySQL). The adapter may rerun the transaction closure after a
//! conflict, so a closure keeps no effects outside the handle.
use sc_storage::{StorageError, StorageValue};

/// Runs a raw SQL read with positional parameters.
#[async_trait::async_trait]
pub trait SqlReader {
    /// Returns one `Vec<StorageValue>` per result row, columns in select order.
    ///
    /// # Errors
    ///
    /// Returns the driver failure mapped to a [`StorageError`], or an invalid
    /// error for an unsupported parameter or column type.
    async fn query(
        &mut self,
        sql: &str,
        params: &[StorageValue],
    ) -> Result<Vec<Vec<StorageValue>>, StorageError>;
}

/// Runs a raw SQL write with positional parameters.
#[async_trait::async_trait]
pub trait SqlWriter: SqlReader {
    /// Returns the number of rows the statement affected.
    ///
    /// # Errors
    ///
    /// Returns the driver failure mapped to a [`StorageError`], or an invalid
    /// error for an unsupported parameter type.
    async fn execute(&mut self, sql: &str, params: &[StorageValue]) -> Result<u64, StorageError>;
}
