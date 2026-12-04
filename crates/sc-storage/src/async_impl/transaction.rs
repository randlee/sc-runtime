use crate::{
    Filter, Order, RowDescription, StorageError, StorageErrorKind, StorageRow, StorageValue,
    TransactionMode, TransactionSpec, validate_key, validate_row_type,
};
use std::{future::Future, num::NonZeroU32, pin::Pin};

/// A producer or driver future that may borrow its open transaction.
pub type TransactionFuture<'a, R> =
    Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>;

/// Adapter side of one open transaction. Inputs have been checked by the handle.
/// Identifiers describe a row; values are bound parameters, never SQL text.
pub trait TransactionDriver: Send {
    /// Whether this error means the database has aborted the whole transaction.
    fn transaction_aborted(&self, _error: &StorageError) -> bool {
        false
    }
    /// Reads the full key, returning owned values in column order.
    fn read<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, Option<Vec<StorageValue>>>;
    /// Stores or replaces one full key.
    fn write<'a>(
        &'a mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()>;
    /// Inserts a new key; an existing key returns kind `Constraint` without ending the run.
    fn insert<'a>(
        &'a mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()>;
    /// Deletes a full key, returning whether it existed.
    fn delete<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, bool>;
    /// Reads an ordered bounded filter, with ascending full-key ties.
    fn read_where<'a>(
        &'a mut self,
        row: RowDescription,
        filter: &'a Filter,
        order: &'a Order,
        limit: NonZeroU32,
    ) -> TransactionFuture<'a, Vec<Vec<StorageValue>>>;
    /// Counts rows meeting a filter.
    fn count<'a>(
        &'a mut self,
        row: RowDescription,
        filter: &'a Filter,
    ) -> TransactionFuture<'a, u64>;
}

/// One borrowed transaction handle, shared by every adapter and row type.
pub struct Transaction<'t> {
    driver: &'t mut dyn TransactionDriver,
    mode: TransactionMode,
    aborted: Option<StorageError>,
}
impl<'t> Transaction<'t> {
    /// Adapters lend their open driver for the producer's run.
    pub fn new(driver: &'t mut dyn TransactionDriver, mode: TransactionMode) -> Self {
        Self {
            driver,
            mode,
            aborted: None,
        }
    }
    /// Returns the producer result unless the database aborted its transaction.
    ///
    /// # Errors
    /// Returns the producer error or the first error that aborted the transaction.
    pub fn finish<R>(self, result: Result<R, StorageError>) -> Result<R, StorageError> {
        result.and_then(|value| match self.aborted {
            Some(error) => Err(error),
            None => Ok(value),
        })
    }
    fn remember<R>(&mut self, result: Result<R, StorageError>) -> Result<R, StorageError> {
        if let Err(error) = &result
            && self.aborted.is_none()
            && self.driver.transaction_aborted(error)
        {
            self.aborted = Some(error.clone());
        }
        result
    }
    /// Reads a full key and decodes owned column values.
    ///
    /// # Errors
    /// Invalid row/key, driver failures, or the row's decode error.
    pub async fn read<T: StorageRow>(
        &mut self,
        key: &[StorageValue],
    ) -> Result<Option<T>, StorageError> {
        validate_key::<T>(key)?;
        let result = self.driver.read(description::<T>(), key).await;
        self.remember(result)?.map(T::decode).transpose()
    }
    /// Stores or replaces one full key inside this run.
    ///
    /// # Errors
    /// Read-only refusal, invalid row/values, codec errors or driver failures.
    pub async fn write<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.writable()?;
        let result = self.driver.write(description::<T>(), encode(row)?).await;
        self.remember(result)
    }
    /// Inserts a new full key; an existing key returns kind `Constraint`.
    ///
    /// # Errors
    /// Read-only refusal, invalid row/values, codec errors or driver failures.
    pub async fn insert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.writable()?;
        let result = self.driver.insert(description::<T>(), encode(row)?).await;
        self.remember(result)
    }
    /// Deletes a full key, returning whether it existed.
    ///
    /// # Errors
    /// Read-only refusal, invalid row/key or driver failures.
    pub async fn delete<T: StorageRow>(
        &mut self,
        key: &[StorageValue],
    ) -> Result<bool, StorageError> {
        self.writable()?;
        validate_key::<T>(key)?;
        let result = self.driver.delete(description::<T>(), key).await;
        self.remember(result)
    }
    /// Reads an ordered bounded filter inside this run.
    ///
    /// # Errors
    /// Invalid row/filter/order, codec errors or driver failures.
    pub async fn read_where<T: StorageRow>(
        &mut self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        filter.validate::<T>()?;
        order.validate::<T>()?;
        let result = self
            .driver
            .read_where(description::<T>(), filter, order, limit)
            .await;
        self.remember(result)?.into_iter().map(T::decode).collect()
    }
    /// Counts rows meeting a filter inside this run.
    ///
    /// # Errors
    /// Invalid row/filter or driver failures.
    pub async fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError> {
        filter.validate::<T>()?;
        let result = self.driver.count(description::<T>(), filter).await;
        self.remember(result)
    }
    fn writable(&self) -> Result<(), StorageError> {
        if self.mode == TransactionMode::ReadOnly {
            return Err(StorageError::new(
                StorageErrorKind::Other,
                "STO.READ_ONLY_TRANSACTION",
                "transaction is read-only",
                false,
                "Use a read-write transaction to change rows.",
            ));
        }
        Ok(())
    }
}
fn description<T: StorageRow>() -> RowDescription {
    RowDescription {
        table: T::TABLE,
        columns: T::COLUMNS,
        key_columns: T::KEY_COLUMNS,
    }
}
fn encode<T: StorageRow>(row: &T) -> Result<Vec<StorageValue>, StorageError> {
    validate_row_type::<T>()?;
    let values = row.encode()?;
    if values.len() != T::COLUMNS.len() {
        return Err(StorageError::invalid(
            "STO.INVALID_VALUE",
            "encoded value count differs from column count",
        ));
    }
    values.iter().try_for_each(StorageValue::validate)?;
    Ok(values)
}

/// Several row operations commit together, or are discarded on producer error.
///
/// Adapters call the producer afresh for every retry, and retry only kind
/// `Conflict` from the producer or commit. The successful run's value is returned
/// after commit. Read-only handles reject every write, insert and delete before
/// calling the driver. The producer and its inputs need not be `'static`.
pub trait AtomicStorage: Send + Sync {
    /// Runs a producer with a handle borrowed from one open transaction.
    ///
    /// Adapter errors, a producer error or a failed commit are `StorageError` values.
    fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        producer: F,
    ) -> impl Future<Output = Result<R, StorageError>> + Send
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send;
}
