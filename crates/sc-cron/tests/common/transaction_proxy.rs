//! Transaction-driver wrapper for deterministic storage-level test controls.
use sc_cron::CronRow;
use sc_storage::blocking::{
    BlockingAtomicStorage, BlockingStorage, BlockingStorageQuery, BlockingTransaction,
    BlockingTransactionDriver, conformance::BlockingMemoryStorage,
};
use sc_storage::{Filter, Order, RowDescription, StorageError, StorageRow, StorageValue};
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

type BeforeWrite = dyn Fn(&CronRow, Option<&CronRow>) -> Result<(), StorageError> + Send + Sync;
type Committed = dyn Fn(&str, &[(CronRow, Option<CronRow>)], &[i64]) + Send + Sync;
type AfterTransaction = dyn Fn(&str) + Send + Sync;
type BeforeTransaction = dyn Fn(&str) -> Result<(), StorageError> + Send + Sync;

/// A real in-memory storage adapter with controlled transaction observations.
#[derive(Clone)]
pub(super) struct ControlledStorage {
    pub(super) inner: BlockingMemoryStorage,
    pub(super) serial: Arc<Mutex<()>>,
    pub(super) before_write: Arc<BeforeWrite>,
    pub(super) before_transaction: Arc<BeforeTransaction>,
    pub(super) committed: Arc<Committed>,
    pub(super) after_transaction: Arc<AfterTransaction>,
}

impl BlockingStorage<CronRow> for ControlledStorage {
    fn read(&self, key: &[StorageValue]) -> Result<Option<CronRow>, StorageError> {
        self.inner.read(key)
    }

    fn read_all(&self) -> Result<Vec<CronRow>, StorageError> {
        self.inner.read_all()
    }

    fn write(&self, row: &CronRow) -> Result<(), StorageError> {
        self.inner.write(row)
    }
}

impl BlockingStorageQuery<CronRow> for ControlledStorage {
    fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<CronRow>, StorageError> {
        self.inner.read_where(filter, order, limit)
    }

    fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        <BlockingMemoryStorage as BlockingStorageQuery<CronRow>>::count(&self.inner, filter)
    }

    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        <BlockingMemoryStorage as BlockingStorageQuery<CronRow>>::delete(&self.inner, key)
    }
}

impl BlockingAtomicStorage for ControlledStorage {
    fn transaction<R, F>(
        &self,
        spec: sc_storage::TransactionSpec,
        mut producer: F,
    ) -> Result<R, StorageError>
    where
        F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>,
    {
        let _serial = self.serial.lock().expect("controlled transaction lock");
        let name = spec.name().to_owned();
        (self.before_transaction)(&name)?;
        let mode = spec.mode();
        let mut writes = Vec::new();
        let mut reads = Vec::new();
        let result = self
            .inner
            .transaction(spec, |inner| {
                writes.clear();
                reads.clear();
                let mut driver = Proxy {
                    transaction: inner,
                    reads: &mut reads,
                    before_write: |row: &CronRow, previous: Option<CronRow>| {
                        (self.before_write)(row, previous.as_ref())?;
                        writes.push((row.clone(), previous));
                        Ok(())
                    },
                };
                let mut transaction = BlockingTransaction::new(&mut driver, mode);
                let result = producer(&mut transaction);
                transaction.finish(result)
            })
            .map_err(|error| {
                if error.kind() == sc_storage::StorageErrorKind::Conflict {
                    error
                } else {
                    StorageError::new(
                        sc_storage::StorageErrorKind::RolledBack,
                        "TEST.ROLLED_BACK",
                        "controlled transaction rolled back",
                        false,
                        "Inspect the original error.",
                    )
                    .with_source(error)
                }
            });
        if result.is_ok() {
            (self.committed)(&name, &writes, &reads);
        }
        drop(_serial);
        if result.is_ok() {
            (self.after_transaction)(&name);
        }
        result
    }
}

struct Sequence(Vec<StorageValue>);

impl StorageRow for Sequence {
    const TABLE: &'static str = "sc_cron_sequence";
    const COLUMNS: &'static [&'static str] = &["id", "last_id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(self.0.clone())
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        Ok(Self(values))
    }
}

/// Observes actual writes before the wrapped transaction commits.
pub(super) struct Proxy<'a, 't, F> {
    pub(super) transaction: &'a mut BlockingTransaction<'t>,
    pub(super) reads: &'a mut Vec<i64>,
    pub(super) before_write: F,
}

impl<F> BlockingTransactionDriver for Proxy<'_, '_, F>
where
    F: FnMut(&CronRow, Option<CronRow>) -> Result<(), StorageError> + Send,
{
    fn read(
        &mut self,
        row: RowDescription,
        key: &[StorageValue],
    ) -> Result<Option<Vec<StorageValue>>, StorageError> {
        if row.table == CronRow::TABLE {
            if let [StorageValue::Integer(id)] = key {
                self.reads.push(*id);
            }
            self.transaction
                .read::<CronRow>(key)?
                .map(|r| r.encode())
                .transpose()
        } else {
            self.transaction
                .read::<Sequence>(key)?
                .map(|r| r.encode())
                .transpose()
        }
    }

    fn write(
        &mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> Result<(), StorageError> {
        if row.table == CronRow::TABLE {
            let row = CronRow::decode(values)?;
            let previous = self
                .transaction
                .read::<CronRow>(&[StorageValue::Integer(row.id)])?;
            (self.before_write)(&row, previous)?;
            self.transaction.write(&row)
        } else {
            self.transaction.write(&Sequence::decode(values)?)
        }
    }

    fn insert(
        &mut self,
        row: RowDescription,
        values: Vec<StorageValue>,
    ) -> Result<(), StorageError> {
        if row.table == CronRow::TABLE {
            let row = CronRow::decode(values)?;
            (self.before_write)(&row, None)?;
            self.transaction.insert(&row)
        } else {
            self.transaction.insert(&Sequence::decode(values)?)
        }
    }

    fn read_where(
        &mut self,
        row: RowDescription,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<Vec<StorageValue>>, StorageError> {
        if row.table == CronRow::TABLE {
            self.transaction
                .read_where::<CronRow>(filter, order, limit)?
                .into_iter()
                .map(|r| r.encode())
                .collect()
        } else {
            self.transaction
                .read_where::<Sequence>(filter, order, limit)?
                .into_iter()
                .map(|r| r.encode())
                .collect()
        }
    }

    fn count(&mut self, row: RowDescription, filter: &Filter) -> Result<u64, StorageError> {
        if row.table == CronRow::TABLE {
            self.transaction.count::<CronRow>(filter)
        } else {
            self.transaction.count::<Sequence>(filter)
        }
    }
}
