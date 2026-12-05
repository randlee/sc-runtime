//! Blocking function of the conformance suite, written against
//! `BlockingStorage<T>` alone. Its expected rows are the ones the async
//! functions of the suite assert for the same stored rows.

use super::{
    BlockingAtomicStorage, BlockingStorage, BlockingStorageQuery, BlockingTransactionDriver,
};
use crate::conformance::Item;
use crate::conformance::fixtures::{
    ALL, NOT_EMPTY, THREE, by, ids, operator_cases, row_count, score_is, scored,
};
use crate::{
    Filter, FilterOperator as Op, RowDescription, StorageError, StorageErrorKind, StorageRow,
    StorageValue as V, TransactionMode, TransactionSpec, validate_key, validate_row_type,
};
use std::num::NonZeroU32;

use crate::conformance::{
    CommitGate, MemoryStorage,
    memory::{
        StoredRow, conflict, constraint, matches_filter, row_key, same_key, select, select_values,
        stored_row, upsert,
    },
};

/// REQ-STO-0012: the blocking `read_where`, `count` and `delete` return what
/// the async methods return for the same rows.
///
/// # Errors
/// Returns the storage's error where the contract promises none.
pub fn read_where_count_delete_match_async<S: BlockingStorageQuery<Item>>(
    storage: &S,
) -> Result<(), StorageError> {
    assert!(storage.read_all()?.is_empty(), "{NOT_EMPTY}");
    let rows = scored();
    for row in &rows {
        storage.write(row)?;
    }
    let by_id = by("id", false)?;
    for (filter, expected) in operator_cases()? {
        let found = storage.read_where(&filter, &by_id, ALL)?;
        assert_eq!(ids(&found), expected, "{filter:?}");
        assert_eq!(storage.count(&filter)?, row_count(&expected), "{filter:?}");
    }
    let found = storage.read_where(&score_is(Op::Ge, &[20])?, &by("score", true)?, THREE)?;
    assert_eq!(found, [rows[4].clone(), rows[3].clone(), rows[2].clone()]);
    let every = Filter::new(vec![])?;
    assert_eq!(
        ids(&storage.read_where(&every, &by("score", false)?, ALL)?),
        [6, 1, 2, 3, 4, 5]
    );
    assert_eq!(storage.count(&every)?, 6);
    assert!(storage.delete(&[V::Integer(1)])?);
    assert!(!storage.delete(&[V::Integer(1)])?);
    assert_eq!(storage.read(&[V::Integer(1)])?, None);
    assert_eq!(storage.count(&every)?, 5);
    Ok(())
}

/// The blocking transaction commits all writes when the producer returns Ok.
pub fn transaction_commits<S>(storage: &S) -> Result<(), StorageError>
where
    S: BlockingAtomicStorage + BlockingStorage<Item>,
{
    assert!(storage.read_all()?.is_empty());
    storage.transaction(
        TransactionSpec::new("blocking conformance commit", TransactionMode::ReadWrite),
        |tx| {
            tx.write(&super::super::conformance::fixtures::item(
                1,
                "committed",
                None,
            ))
        },
    )?;
    assert_eq!(
        storage.read_all()?,
        [super::super::conformance::fixtures::item(
            1,
            "committed",
            None
        )]
    );
    Ok(())
}

/// A producer error discards its writes and is returned to the caller.
pub fn transaction_rolls_back<S>(storage: &S) -> Result<(), StorageError>
where
    S: BlockingAtomicStorage + BlockingStorage<Item>,
{
    assert!(storage.read_all()?.is_empty());
    let result: Result<(), StorageError> = storage.transaction(
        TransactionSpec::new("blocking conformance rollback", TransactionMode::ReadWrite),
        |tx| {
            tx.write(&super::super::conformance::fixtures::item(
                1,
                "discarded",
                None,
            ))?;
            Err(StorageError::new(
                StorageErrorKind::Other,
                "CONFORMANCE.PRODUCER",
                "producer refused",
                false,
                "Correct the producer input.",
            ))
        },
    );
    assert_eq!(result.unwrap_err().code(), "CONFORMANCE.PRODUCER");
    assert!(storage.read_all()?.is_empty());
    Ok(())
}

/// The read-only handle rejects mutations before invoking the adapter.
pub fn read_only_transaction_refuses_writes<S>(storage: &S) -> Result<(), StorageError>
where
    S: BlockingAtomicStorage + BlockingStorage<Item>,
{
    assert!(storage.read_all()?.is_empty());
    let result = storage.transaction(
        TransactionSpec::new("blocking conformance read only", TransactionMode::ReadOnly),
        |tx| {
            tx.write(&super::super::conformance::fixtures::item(
                1, "refused", None,
            ))
        },
    );
    let error = result.unwrap_err();
    let error = crate::conformance::original_failure(&error);
    assert_eq!(error.kind(), StorageErrorKind::Other);
    assert_eq!(error.code(), "STO.READ_ONLY_TRANSACTION");
    assert!(storage.read_all()?.is_empty());
    Ok(())
}

/// Transaction queries return the same filtered rows as queries outside it.
pub fn transaction_query_matches_plain_query<S>(storage: &S) -> Result<(), StorageError>
where
    S: BlockingAtomicStorage + BlockingStorageQuery<Item>,
{
    assert!(storage.read_all()?.is_empty());
    let row = super::super::conformance::fixtures::item(1, "query", Some(7));
    let (inserted, count) = storage.transaction(
        TransactionSpec::new("blocking conformance query", TransactionMode::ReadWrite),
        |tx| {
            tx.insert(&row)?;
            assert_eq!(
                tx.insert(&row).unwrap_err().kind(),
                StorageErrorKind::Constraint
            );
            let filter = Filter::new(vec![])?;
            let order = super::super::conformance::fixtures::by("id", false)?;
            Ok((
                tx.read_where::<Item>(&filter, &order, ALL)?,
                tx.count::<Item>(&filter)?,
            ))
        },
    )?;
    let filter = Filter::new(vec![])?;
    let order = super::super::conformance::fixtures::by("id", false)?;
    let plain = storage.read_where(&filter, &order, ALL)?;
    assert_eq!(inserted, plain);
    assert_eq!(count, storage.count(&filter)?);
    assert_eq!(count, 1);
    Ok(())
}

/// A conflict reruns the producer and returns the value from its successful run.
pub fn transaction_retries_conflict<S: BlockingAtomicStorage>(
    storage: &S,
) -> Result<(), StorageError> {
    let mut calls = 0;
    storage.transaction(
        TransactionSpec::new("blocking conformance conflict", TransactionMode::ReadOnly),
        |_| {
            calls += 1;
            if calls == 1 {
                Err(StorageError::new(
                    StorageErrorKind::Conflict,
                    "CONFORMANCE.CONFLICT",
                    "controlled producer conflict",
                    true,
                    "Retry the transaction.",
                ))
            } else {
                Ok(())
            }
        },
    )?;
    assert_eq!(calls, 2);
    Ok(())
}

/// In-memory blocking adapter used to exercise the public blocking contract.
#[derive(Clone, Default)]
pub struct BlockingMemoryStorage {
    inner: MemoryStorage,
}

impl BlockingMemoryStorage {
    /// Creates an empty independent store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes the next commit report a serialization conflict.
    pub fn fail_next_commit_with_conflict(&self) {
        self.inner.fail_next_commit_with_conflict();
    }

    /// Holds the next commit until the returned gate is released.
    pub fn hold_commit(&self) -> CommitGate {
        self.inner.hold_commit()
    }
}

impl<T: StorageRow> BlockingStorage<T> for BlockingMemoryStorage {
    fn read(&self, key: &[V]) -> Result<Option<T>, StorageError> {
        validate_key::<T>(key)?;
        let rows = self
            .inner
            .db
            .rows
            .lock()
            .map_err(|_| crate::conformance::memory::poison_error())?;
        rows.iter()
            .find(|row| row.table == T::TABLE && row_key(row) == key)
            .map(|row| T::decode(row.values.clone()))
            .transpose()
    }

    fn read_all(&self) -> Result<Vec<T>, StorageError> {
        validate_row_type::<T>()?;
        let rows = self
            .inner
            .db
            .rows
            .lock()
            .map_err(|_| crate::conformance::memory::poison_error())?;
        rows.iter()
            .filter(|row| row.table == T::TABLE)
            .map(|row| T::decode(row.values.clone()))
            .collect()
    }

    fn write(&self, row: &T) -> Result<(), StorageError> {
        let stored = stored_row(row)?;
        let mut rows = self
            .inner
            .db
            .rows
            .lock()
            .map_err(|_| crate::conformance::memory::poison_error())?;
        upsert(&mut rows, stored);
        self.inner.mark_changed();
        Ok(())
    }
}

impl<T: StorageRow> BlockingStorageQuery<T> for BlockingMemoryStorage {
    fn read_where(
        &self,
        filter: &Filter,
        order: &crate::Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        filter.validate::<T>()?;
        order.validate::<T>()?;
        let rows = self
            .inner
            .db
            .rows
            .lock()
            .map_err(|_| crate::conformance::memory::poison_error())?;
        select::<T>(&rows, filter, order, limit)
    }

    fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        filter.validate::<T>()?;
        let rows = self
            .inner
            .db
            .rows
            .lock()
            .map_err(|_| crate::conformance::memory::poison_error())?;
        Ok(rows
            .iter()
            .filter(|row| row.table == T::TABLE && matches_filter(row, filter))
            .count() as u64)
    }

    fn delete(&self, key: &[V]) -> Result<bool, StorageError> {
        validate_key::<T>(key)?;
        let mut rows = self
            .inner
            .db
            .rows
            .lock()
            .map_err(|_| crate::conformance::memory::poison_error())?;
        if let Some(index) = rows
            .iter()
            .position(|row| row.table == T::TABLE && row_key(row) == key)
        {
            rows.remove(index);
            self.inner.mark_changed();
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

struct BlockingMemoryDriver<'a> {
    rows: &'a mut Vec<StoredRow>,
}

impl crate::blocking::BlockingTransactionDriver for BlockingMemoryDriver<'_> {
    fn transaction_aborted(&self, error: &StorageError) -> bool {
        error.kind() == StorageErrorKind::Conflict
    }
    fn read(&mut self, row: RowDescription, key: &[V]) -> Result<Option<Vec<V>>, StorageError> {
        Ok(self
            .rows
            .iter()
            .find(|stored| stored.table == row.table && row_key(stored) == key)
            .map(|stored| stored.values.clone()))
    }
    fn write(&mut self, row: RowDescription, values: Vec<V>) -> Result<(), StorageError> {
        upsert(
            self.rows,
            StoredRow {
                table: row.table,
                columns: row.columns,
                keys: row.key_columns,
                values,
            },
        );
        Ok(())
    }
    fn insert(&mut self, row: RowDescription, values: Vec<V>) -> Result<(), StorageError> {
        let new = StoredRow {
            table: row.table,
            columns: row.columns,
            keys: row.key_columns,
            values,
        };
        if self.rows.iter().any(|current| same_key(current, &new)) {
            return Err(constraint());
        }
        self.rows.push(new);
        Ok(())
    }
    fn read_where(
        &mut self,
        row: RowDescription,
        filter: &Filter,
        order: &crate::Order,
        limit: NonZeroU32,
    ) -> Result<Vec<Vec<V>>, StorageError> {
        select_values(self.rows, row, filter, order, limit)
    }
    fn count(&mut self, row: RowDescription, filter: &Filter) -> Result<u64, StorageError> {
        Ok(self
            .rows
            .iter()
            .filter(|stored| stored.table == row.table && matches_filter(stored, filter))
            .count() as u64)
    }
}

impl BlockingAtomicStorage for BlockingMemoryStorage {
    fn transaction<R, F>(&self, spec: TransactionSpec, mut producer: F) -> Result<R, StorageError>
    where
        F: FnMut(&mut crate::blocking::BlockingTransaction<'_>) -> Result<R, StorageError>,
    {
        let mut attempts = 0;
        loop {
            let (mut working, revision) = self.inner.snapshot()?;
            let (result, aborted) = {
                let mut driver = BlockingMemoryDriver { rows: &mut working };
                let result = {
                    let mut tx =
                        crate::blocking::BlockingTransaction::new(&mut driver, spec.mode());
                    let produced = producer(&mut tx);
                    tx.finish(produced)
                };
                let aborted = result
                    .as_ref()
                    .err()
                    .is_some_and(|error| driver.transaction_aborted(error));
                (result, aborted)
            };
            let value = match result {
                Ok(value) => value,
                Err(error) if aborted => {
                    attempts += 1;
                    if attempts < 5 {
                        continue;
                    }
                    return Err(error);
                }
                Err(error) => return Err(error),
            };
            if spec.mode() == TransactionMode::ReadOnly {
                return Ok(value);
            }
            if self.inner.consume_conflict() {
                attempts += 1;
                if attempts < 5 {
                    continue;
                }
                return Err(conflict());
            }
            match self.inner.commit_snapshot(revision, working) {
                Ok(()) => return Ok(value),
                Err(error) if error.kind() == StorageErrorKind::Conflict => {
                    attempts += 1;
                    if attempts < 5 {
                        continue;
                    }
                    return Err(error);
                }
                Err(error) => return Err(error),
            }
        }
    }
}

/// Runs the blocking conformance operations against fresh adapter instances.
pub fn run_blocking_suite<A, F>(make: F) -> Result<(), StorageError>
where
    A: BlockingAtomicStorage + BlockingStorage<Item> + BlockingStorageQuery<Item>,
    F: Fn() -> A,
{
    transaction_commits(&make())?;
    transaction_rolls_back(&make())?;
    read_only_transaction_refuses_writes(&make())?;
    transaction_query_matches_plain_query(&make())?;
    transaction_retries_conflict(&make())?;
    read_where_count_delete_match_async(&make())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, thread};

    #[test]
    fn blocking_double_passes_suite() {
        let _guard = hexide_testing::HangGuard::new();
        run_blocking_suite(BlockingMemoryStorage::new).unwrap();
    }

    #[test]
    fn blocking_gate_releases_a_held_commit() {
        let _guard = hexide_testing::HangGuard::new();
        let storage = BlockingMemoryStorage::new();
        let gate = storage.hold_commit();
        let worker_storage = storage.clone();
        let worker = thread::spawn(move || {
            worker_storage.transaction(
                TransactionSpec::new("held commit", TransactionMode::ReadWrite),
                |tx| tx.write(&crate::conformance::fixtures::item(1, "held", None)),
            )
        });
        gate.wait_parked();
        assert!(
            BlockingStorage::<Item>::read_all(&storage)
                .unwrap()
                .is_empty()
        );
        gate.release();
        worker.join().unwrap().unwrap();
        assert_eq!(
            BlockingStorage::<Item>::read_all(&storage).unwrap().len(),
            1
        );
    }

    #[test]
    fn blocking_conflicting_commit_retries_without_erasing_other_writer() {
        let _guard = hexide_testing::HangGuard::new();
        use std::sync::atomic::{AtomicUsize, Ordering};

        let storage = BlockingMemoryStorage::new();
        let gate = storage.hold_commit();
        let attempts = Arc::new(AtomicUsize::new(0));
        let worker_attempts = Arc::clone(&attempts);
        let worker_storage = storage.clone();
        let worker = thread::spawn(move || {
            worker_storage.transaction(
                TransactionSpec::new("parked writer", TransactionMode::ReadWrite),
                move |tx| {
                    worker_attempts.fetch_add(1, Ordering::SeqCst);
                    tx.write(&crate::conformance::fixtures::item(1, "parked", None))
                },
            )
        });
        gate.wait_parked();
        storage
            .transaction(
                TransactionSpec::new("intervening writer", TransactionMode::ReadWrite),
                |tx| tx.write(&crate::conformance::fixtures::item(2, "intervening", None)),
            )
            .unwrap();
        gate.release();
        worker.join().unwrap().unwrap();

        let ids: Vec<_> = BlockingStorage::<Item>::read_all(&storage)
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect();
        assert_eq!(ids, [2, 1]);
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn blocking_read_only_transaction_does_not_replace_concurrent_write() {
        let _guard = hexide_testing::HangGuard::new();
        use std::sync::mpsc;

        let storage = BlockingMemoryStorage::new();
        let (started_tx, started_rx) = mpsc::sync_channel(0);
        let (release_tx, release_rx) = mpsc::sync_channel(0);
        let worker_storage = storage.clone();
        let worker = thread::spawn(move || {
            worker_storage.transaction(
                TransactionSpec::new("read-only observer", TransactionMode::ReadOnly),
                move |_| {
                    started_tx.send(()).unwrap();
                    hexide_testing::recv_guarded(
                        &release_rx,
                        &"blocking memory transaction release",
                    );
                    Ok(())
                },
            )
        });
        hexide_testing::recv_guarded(&started_rx, &"blocking memory transaction started");
        BlockingStorage::<Item>::write(
            &storage,
            &crate::conformance::fixtures::item(2, "intervening", None),
        )
        .unwrap();
        release_tx.send(()).unwrap();
        worker.join().unwrap().unwrap();
        assert_eq!(
            BlockingStorage::<Item>::read_all(&storage)
                .unwrap()
                .into_iter()
                .map(|row| row.id)
                .collect::<Vec<_>>(),
            [2]
        );
    }
}
