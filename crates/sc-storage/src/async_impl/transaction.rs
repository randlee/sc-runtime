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
    pending: bool,
}
impl<'t> Transaction<'t> {
    /// Adapters lend their open driver for the producer's run.
    pub fn new(driver: &'t mut dyn TransactionDriver, mode: TransactionMode) -> Self {
        Self {
            driver,
            mode,
            aborted: None,
            pending: false,
        }
    }
    /// Returns the producer result unless a mutation was dropped or the database aborted.
    ///
    /// # Errors
    /// Returns the first abort error, an incomplete-mutation error, or the producer error.
    pub fn finish<R>(self, result: Result<R, StorageError>) -> Result<R, StorageError> {
        match self.aborted {
            Some(error) => Err(error),
            None if self.pending => Err(StorageError::new(
                StorageErrorKind::Other,
                "STO.INCOMPLETE_OPERATION",
                "a write or insert did not complete",
                false,
                "Complete each write before the producer returns, then run the transaction again.",
            )),
            None => result,
        }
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
        self.check(false)?;
        validate_key::<T>(key)?;
        let result = self.driver.read(description::<T>(), key).await;
        self.remember(result)?.map(T::decode).transpose()
    }
    /// Stores or replaces one full key inside this run.
    ///
    /// # Errors
    /// Read-only refusal, invalid row/values, codec errors or driver failures.
    pub async fn write<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.check(true)?;
        let op = self.driver.write(description::<T>(), encode(row)?);
        let result = tracked(&mut self.pending, op).await;
        self.remember(result)
    }
    /// Inserts a new full key; an existing key returns kind `Constraint`.
    ///
    /// # Errors
    /// Read-only refusal, invalid row/values, codec errors or driver failures.
    pub async fn insert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError> {
        self.check(true)?;
        let op = self.driver.insert(description::<T>(), encode(row)?);
        let result = tracked(&mut self.pending, op).await;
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
        self.check(false)?;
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
        self.check(false)?;
        filter.validate::<T>()?;
        let result = self.driver.count(description::<T>(), filter).await;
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
async fn tracked<T>(incomplete: &mut bool, future: impl Future<Output = T>) -> T {
    let previous = std::mem::replace(incomplete, true);
    let result = future.await;
    *incomplete = previous;
    result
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::Future,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::{Context, Poll, Waker},
    };

    struct Row;

    impl StorageRow for Row {
        const TABLE: &'static str = "rows";
        const COLUMNS: &'static [&'static str] = &["id"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];

        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![StorageValue::Integer(1)])
        }

        fn decode(_: Vec<StorageValue>) -> Result<Self, StorageError> {
            Ok(Self)
        }
    }

    #[derive(Default)]
    struct CountingDriver {
        writes: Arc<AtomicUsize>,
        inserts: Arc<AtomicUsize>,
        pending_write: bool,
        pending_insert: bool,
    }

    impl TransactionDriver for CountingDriver {
        fn read<'a>(
            &'a mut self,
            _: RowDescription,
            _: &'a [StorageValue],
        ) -> TransactionFuture<'a, Option<Vec<StorageValue>>> {
            Box::pin(std::future::pending())
        }

        fn write<'a>(
            &'a mut self,
            _: RowDescription,
            _: Vec<StorageValue>,
        ) -> TransactionFuture<'a, ()> {
            self.writes.fetch_add(1, Ordering::SeqCst);
            if std::mem::take(&mut self.pending_write) {
                Box::pin(std::future::pending())
            } else {
                Box::pin(std::future::ready(Ok(())))
            }
        }

        fn insert<'a>(
            &'a mut self,
            _: RowDescription,
            _: Vec<StorageValue>,
        ) -> TransactionFuture<'a, ()> {
            self.inserts.fetch_add(1, Ordering::SeqCst);
            if std::mem::take(&mut self.pending_insert) {
                Box::pin(std::future::pending())
            } else {
                Box::pin(std::future::ready(Ok(())))
            }
        }

        fn read_where<'a>(
            &'a mut self,
            _: RowDescription,
            _: &'a Filter,
            _: &'a Order,
            _: NonZeroU32,
        ) -> TransactionFuture<'a, Vec<Vec<StorageValue>>> {
            unreachable!("read_where is not used by this test")
        }

        fn count<'a>(&'a mut self, _: RowDescription, _: &'a Filter) -> TransactionFuture<'a, u64> {
            unreachable!("count is not used by this test")
        }
    }

    #[test]
    fn read_only_write_and_insert_refuse_before_calling_the_driver() {
        let mut driver = CountingDriver::default();
        let writes = driver.writes.clone();
        let inserts = driver.inserts.clone();
        let mut transaction = Transaction::new(&mut driver, TransactionMode::ReadOnly);
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);

        let mut write = Box::pin(transaction.write(&Row));
        let write_error = match Future::poll(write.as_mut(), &mut context) {
            Poll::Ready(Err(error)) => error,
            Poll::Ready(Ok(())) => panic!("read-only write unexpectedly succeeded"),
            Poll::Pending => panic!("read-only write unexpectedly waited"),
        };
        assert_eq!(write_error.code(), "STO.READ_ONLY_TRANSACTION");
        assert_eq!(write_error.kind(), StorageErrorKind::Other);
        assert!(!write_error.retryable());
        drop(write);

        let mut insert = Box::pin(transaction.insert(&Row));
        let insert_error = match Future::poll(insert.as_mut(), &mut context) {
            Poll::Ready(Err(error)) => error,
            Poll::Ready(Ok(())) => panic!("read-only insert unexpectedly succeeded"),
            Poll::Pending => panic!("read-only insert unexpectedly waited"),
        };
        assert_eq!(insert_error.code(), "STO.READ_ONLY_TRANSACTION");
        assert_eq!(insert_error.kind(), StorageErrorKind::Other);
        assert!(!insert_error.retryable());
        drop(insert);

        assert_eq!(writes.load(Ordering::SeqCst), 0);
        assert_eq!(inserts.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn dropped_mutations_stay_incomplete_after_a_completed_write() {
        for insert in [false, true] {
            let mut driver = CountingDriver {
                pending_write: !insert,
                pending_insert: insert,
                ..CountingDriver::default()
            };
            let mut transaction = Transaction::new(&mut driver, TransactionMode::ReadWrite);
            let mut cx = Context::from_waker(Waker::noop());
            if insert {
                let mut op = Box::pin(transaction.insert(&Row));
                assert!(op.as_mut().poll(&mut cx).is_pending());
            } else {
                let mut op = Box::pin(transaction.write(&Row));
                assert!(op.as_mut().poll(&mut cx).is_pending());
            }
            let mut later = Box::pin(transaction.write(&Row));
            assert!(matches!(later.as_mut().poll(&mut cx), Poll::Ready(Ok(()))));
            drop(later);
            let error = transaction.finish(Ok(())).unwrap_err();
            assert_eq!(
                (error.code(), error.kind(), error.retryable()),
                ("STO.INCOMPLETE_OPERATION", StorageErrorKind::Other, false)
            );
            assert_eq!(
                error.recovery(),
                "Complete each write before the producer returns, then run the transaction again."
            );
        }
    }

    #[test]
    fn completed_write_and_dropped_read_do_not_fail_finish() {
        let mut driver = CountingDriver::default();
        let mut transaction = Transaction::new(&mut driver, TransactionMode::ReadWrite);
        let mut cx = Context::from_waker(Waker::noop());
        let mut write = Box::pin(transaction.write(&Row));
        assert!(matches!(write.as_mut().poll(&mut cx), Poll::Ready(Ok(()))));
        drop(write);
        let mut read = Box::pin(transaction.read::<Row>(&[StorageValue::Integer(1)]));
        assert!(read.as_mut().poll(&mut cx).is_pending());
        drop(read);
        assert!(transaction.finish(Ok(())).is_ok());
    }
    #[test]
    fn earlier_abort_error_has_priority_over_an_incomplete_write() {
        let mut driver = CountingDriver {
            pending_write: true,
            ..CountingDriver::default()
        };
        let mut transaction = Transaction::new(&mut driver, TransactionMode::ReadWrite);
        transaction.aborted = Some(StorageError::invalid("TEST.ABORT", "first"));
        transaction.pending = true;
        assert_eq!(transaction.finish(Ok(())).unwrap_err().code(), "TEST.ABORT");
    }
}
