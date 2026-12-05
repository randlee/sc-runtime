use crate::{
    Filter, Order, RowDescription, StorageError, StorageErrorKind, StorageRow, StorageValue,
    TransactionMode, TransactionSpec, validate_key, validate_row_type,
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
        let result = self.driver.read(description::<T>(), key);
        self.remember(result)?.map(T::decode).transpose()
    }

    /// Stores or replaces one full key inside this run.
    pub fn write<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.check(true)?;
        let values = encode(row)?;
        let result = self.driver.write(description::<T>(), values);
        self.remember(result)
    }

    /// Inserts a new full key inside this run.
    pub fn insert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.check(true)?;
        let values = encode(row)?;
        let result = self.driver.insert(description::<T>(), values);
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
            .read_where(description::<T>(), filter, order, limit);
        self.remember(result)?.into_iter().map(T::decode).collect()
    }

    /// Counts rows matching a filter inside this run.
    pub fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError> {
        self.check(false)?;
        filter.validate::<T>()?;
        let result = self.driver.count(description::<T>(), filter);
        self.remember(result)
    }

    fn check(&self, write: bool) -> Result<(), StorageError> {
        if let Some(error) = &self.aborted {
            return Err(error.clone());
        }
        if write && self.mode == TransactionMode::ReadOnly {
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

/// Atomic blocking transaction contract. A successful producer commits; an
/// error rolls back. Adapters rerun the producer when a transaction aborts.
pub trait BlockingAtomicStorage: Send + Sync {
    /// Runs a producer with a handle borrowed from one open transaction.
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> Result<R, StorageError>
    where
        F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>;
}

fn description<T: StorageRow>() -> RowDescription {
    RowDescription::of::<T>()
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
