use crate::{
    Filter, Order, RowDescription, StorageError, StorageRow, StorageValue, TransactionMode,
    TransactionSpec, row::encode_values, transaction::check_admission, validate_key,
};
use std::num::NonZeroU32;

/// Adapter side of one open synchronous transaction.
pub trait BlockingTransactionDriver: Send {
    /// Whether this error means the database has aborted the whole transaction.
    fn transaction_aborted(&self, _error: &StorageError) -> bool {
        false
    }
    /// Reads the full key, returning owned values in column order.
    fn read(
        &mut self,
        row: RowDescription,
        key: &[StorageValue],
    ) -> Result<Option<Vec<StorageValue>>, StorageError>;
    /// Stores or replaces one full key.
    fn write(&mut self, row: RowDescription, values: Vec<StorageValue>)
    -> Result<(), StorageError>;
    /// Inserts a new key; an existing key is a constraint error.
    fn insert(
        &mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> Result<(), StorageError>;
    /// Reads an ordered bounded filter.
    fn read_where(
        &mut self,
        row: RowDescription,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<Vec<StorageValue>>, StorageError>;
    /// Counts rows meeting a filter.
    fn count(&mut self, row: RowDescription, filter: &Filter) -> Result<u64, StorageError>;
}

/// One borrowed transaction handle shared by every adapter and row type.
pub struct BlockingTransaction<'t> {
    driver: &'t mut dyn BlockingTransactionDriver,
    mode: TransactionMode,
    aborted: Option<StorageError>,
}

impl<'t> BlockingTransaction<'t> {
    /// Adapters lend their open driver for the producer's run.
    pub fn new(driver: &'t mut dyn BlockingTransactionDriver, mode: TransactionMode) -> Self {
        Self {
            driver,
            mode,
            aborted: None,
        }
    }

    /// Returns the producer result unless the database aborted the transaction.
    pub fn finish<R>(self, result: Result<R, StorageError>) -> Result<R, StorageError> {
        self.aborted.map_or(result, Err)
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

    /// Reads and decodes a full key.
    pub fn read<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, StorageError> {
        self.check(false)?;
        validate_key::<T>(key)?;
        let result = self.driver.read(RowDescription::of::<T>(), key);
        self.remember(result)?.map(T::decode).transpose()
    }

    /// Stores or replaces one full key inside this run.
    pub fn write<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.check(true)?;
        let values = encode_values(row)?;
        let result = self.driver.write(RowDescription::of::<T>(), values);
        self.remember(result)
    }

    /// Inserts a new full key inside this run.
    pub fn insert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.check(true)?;
        let values = encode_values(row)?;
        let result = self.driver.insert(RowDescription::of::<T>(), values);
        self.remember(result)
    }

    /// Reads an ordered bounded filter inside this run.
    pub fn read_where<T: StorageRow>(
        &mut self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        self.check(false)?;
        filter.validate::<T>()?;
        order.validate::<T>()?;
        let result = self
            .driver
            .read_where(RowDescription::of::<T>(), filter, order, limit);
        self.remember(result)?.into_iter().map(T::decode).collect()
    }

    /// Counts rows matching a filter inside this run.
    pub fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError> {
        self.check(false)?;
        filter.validate::<T>()?;
        let result = self.driver.count(RowDescription::of::<T>(), filter);
        self.remember(result)
    }

    fn check(&self, write: bool) -> Result<(), StorageError> {
        check_admission(self.mode, self.aborted.as_ref(), write)
    }
}

/// Atomic blocking transaction contract. A successful producer commits; an
/// error rolls back. Adapters rerun the producer only for `Conflict`, document a
/// finite attempt cap, and return the final `Conflict` when it is exhausted.
/// A provider that confirms rollback may return `RolledBack` with the original
/// producer failure as its source; an exhausted conflict remains `Conflict`.
pub trait BlockingAtomicStorage: Send + Sync {
    /// Runs a producer with a handle borrowed from one open transaction.
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> Result<R, StorageError>
    where
        F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>;
}
