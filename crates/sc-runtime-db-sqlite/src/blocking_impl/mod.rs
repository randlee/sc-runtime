//! Synchronous ports; the native queue and bridge perform all SQLite work.
use crate::{
    SharedDb,
    transaction::{Command, Driver},
    writer::ops::{ReadKind, ReadOp, ReadOutput, WriteOp, count, decode, rows},
};
use sc_storage::blocking::{
    BlockingAtomicStorage, BlockingStorage, BlockingStorageQuery, BlockingTransaction,
    BlockingTransactionDriver,
};
use sc_storage::{
    Filter, Order, RowDescription, StorageError, StorageRow, StorageValue, TransactionSpec,
};
use std::num::NonZeroU32;

impl SharedDb {
    fn blocking_read<T: StorageRow>(&self, kind: ReadKind) -> Result<ReadOutput, StorageError> {
        let op = ReadOp::new::<T>(kind)?;
        self.read_pool
            .submit_blocking(self.read_pool.request_deadline(), move |connection, _| {
                Ok(op.execute(connection))
            })
            .map_err(StorageError::from)?
    }
}
impl<T: StorageRow> BlockingStorage<T> for SharedDb {
    fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError> {
        decode(self.blocking_read::<T>(ReadKind::Key(key.to_vec()))?).map(|mut rows| rows.pop())
    }
    fn read_all(&self) -> Result<Vec<T>, StorageError> {
        decode(self.blocking_read::<T>(ReadKind::All)?)
    }
    fn write(&self, row: &T) -> Result<(), StorageError> {
        self.writer.submit(WriteOp::write(row)?).map(|_| ())
    }
}
impl<T: StorageRow> BlockingStorageQuery<T> for SharedDb {
    fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        decode(self.blocking_read::<T>(ReadKind::Where(
            filter.clone(),
            order.clone(),
            limit.get(),
        ))?)
    }
    fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        count(self.blocking_read::<T>(ReadKind::Count(filter.clone()))?)
    }
    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        self.writer
            .submit(WriteOp::delete::<T>(key)?)
            .map(|n| n != 0)
    }
}
impl Driver {
    fn read_blocking(
        &mut self,
        row: RowDescription,
        kind: ReadKind,
    ) -> Result<ReadOutput, StorageError> {
        self.call_blocking(|reply| Command::Read(ReadOp::from_description(row, kind), reply))
    }
}
impl BlockingTransactionDriver for Driver {
    fn transaction_aborted(&self, _: &StorageError) -> bool {
        self.aborted()
    }
    fn read(
        &mut self,
        row: RowDescription,
        key: &[StorageValue],
    ) -> Result<Option<Vec<StorageValue>>, StorageError> {
        rows(self.read_blocking(row, ReadKind::Key(key.to_vec()))?).map(|mut rows| rows.pop())
    }
    fn write(
        &mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> Result<(), StorageError> {
        self.call_blocking(|reply| {
            Command::Write(WriteOp::from_description(row, values, false), reply)
        })
        .map(|_| ())
    }
    fn insert(
        &mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> Result<(), StorageError> {
        self.call_blocking(|reply| {
            Command::Write(WriteOp::from_description(row, values, true), reply)
        })
        .map(|_| ())
    }
    fn read_where(
        &mut self,
        row: RowDescription,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<Vec<StorageValue>>, StorageError> {
        rows(self.read_blocking(
            row,
            ReadKind::Where(filter.clone(), order.clone(), limit.get()),
        )?)
    }
    fn count(&mut self, row: RowDescription, filter: &Filter) -> Result<u64, StorageError> {
        count(self.read_blocking(row, ReadKind::Count(filter.clone()))?)
    }
}
impl BlockingAtomicStorage for SharedDb {
    /// Runs synchronously. Call from a native caller thread, never a writer thread or async runtime worker.
    fn transaction<R, F>(&self, spec: TransactionSpec, mut producer: F) -> Result<R, StorageError>
    where
        F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>,
    {
        let mut attempts = 0;
        loop {
            let result = (|| {
                let mut driver = Driver::open_blocking(self)?;
                let result = {
                    let mut handle = BlockingTransaction::new(&mut driver, spec.mode());
                    let result = producer(&mut handle);
                    handle.finish(result)
                };
                let finished = driver.finish_blocking(result.is_ok());
                crate::transaction::finish_result(result, finished)
            })();
            match result {
                Err(error) if crate::transaction::retry(&error, &mut attempts) => continue,
                result => return result,
            }
        }
    }
}
