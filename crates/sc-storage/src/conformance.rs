//! Conformance suite of REQ-STO-0006: the suite's row types, their create
//! statements for each engine, and the generic test functions that an adapter
//! crate calls from its tests.
//!
//! An adapter test creates the two tables from the create statements of its
//! engine through its own path, then calls each function with both tables
//! empty. A function returns a `StorageError` that the storage returned where
//! none was expected, and panics only on a failed assertion.

use crate::{StorageError, StorageRow, StorageValue as V};

#[cfg(feature = "async")]
pub use crate::async_impl::conformance::*;

#[cfg(any(feature = "async", feature = "blocking"))]
pub use memory::{CommitGate, MemoryStorage};

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) fn original_failure(error: &crate::StorageError) -> &crate::StorageError {
    if error.kind() == crate::StorageErrorKind::RolledBack {
        std::error::Error::source(error)
            .and_then(|source| source.downcast_ref::<crate::StorageError>())
            .expect("rolled-back error retains its original storage failure")
    } else {
        error
    }
}

#[cfg(feature = "blocking")]
pub use crate::blocking::conformance::{BlockingMemoryStorage, run_blocking_suite};

/// Runs the async conformance operations against fresh adapter instances.
#[cfg(feature = "async")]
pub async fn run_async_suite<A, F>(make: F) -> Result<(), StorageError>
where
    A: crate::AtomicStorage
        + crate::Storage<Item>
        + crate::Storage<Pair>
        + crate::StorageQuery<Item>
        + crate::StorageQuery<Pair>,
    F: Fn() -> A,
{
    use crate::async_impl::conformance as suite;
    suite::write_read_replace_read_all(&make()).await?;
    suite::two_column_key_write_read_replace_read_all(&make()).await?;
    suite::text_with_quote_round_trips(&make()).await?;
    suite::read_where_one_condition_descending_limit(&make()).await?;
    suite::read_where_two_conditions(&make()).await?;
    suite::read_where_each_operator(&make()).await?;
    suite::is_null_and_is_not_null(&make()).await?;
    suite::text_byte_order(&make()).await?;
    suite::null_order_column_place(&make()).await?;
    suite::delete_keeps_row_sharing_first_key(&make()).await?;
    suite::equal_order_column_ascending_key(&make()).await?;
    suite::count_each_filter(&make()).await?;
    suite::delete_true_then_false(&make()).await?;
    suite::unknown_column_is_refused(&make()).await?;
    suite::transaction_commits_two_row_types(&make()).await?;
    suite::transaction_rolls_back_producer_error(&make()).await?;
    suite::transaction_handle_crud_and_queries(&make()).await?;
    suite::read_only_transaction_refuses_mutations(&make()).await?;
    suite::transaction_retries_conflict(&make()).await?;
    suite::transaction_read_where_honors_large_limit(&make()).await?;
    Ok(())
}

/// Create statements of the suite's tables for Postgres.
pub const POSTGRES_CREATE_STATEMENTS: &[&str] = &[
    r#"CREATE TABLE "conformance_items" ("id" BIGINT PRIMARY KEY CHECK ("id" >= 0), "label" TEXT NOT NULL, "score" BIGINT, "ratio" DOUBLE PRECISION NOT NULL)"#,
    r#"CREATE TABLE "conformance_pairs" ("tenant" TEXT NOT NULL, "sequence" BIGINT NOT NULL, "payload" BYTEA NOT NULL, PRIMARY KEY ("tenant", "sequence"))"#,
];

/// Create statements of the suite's tables for MySQL. The text key column is
/// bounded and binary-collated because MySQL keys need both.
pub const MYSQL_CREATE_STATEMENTS: &[&str] = &[
    "CREATE TABLE `conformance_items` (`id` BIGINT PRIMARY KEY CHECK (`id` >= 0), `label` TEXT NOT NULL, `score` BIGINT, `ratio` DOUBLE NOT NULL)",
    "CREATE TABLE `conformance_pairs` (`tenant` VARCHAR(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL, `sequence` BIGINT NOT NULL, `payload` LONGBLOB NOT NULL, PRIMARY KEY (`tenant`, `sequence`))",
];

/// Suite row with one key column, a text, a nullable integer and a real.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Key column.
    pub id: i64,
    /// Text column, never null.
    pub label: String,
    /// Integer column that may be null.
    pub score: Option<i64>,
    /// Real column, never null.
    pub ratio: f64,
}

impl StorageRow for Item {
    const TABLE: &'static str = "conformance_items";
    const COLUMNS: &'static [&'static str] = &["id", "label", "score", "ratio"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Integer(self.id),
            V::Text(self.label.clone()),
            self.score.map_or(V::Null, V::Integer),
            V::Real(self.ratio),
        ])
    }

    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 4]>::try_from(values) {
            Ok([V::Integer(id), V::Text(label), score, V::Real(ratio)]) => {
                let score = match score {
                    V::Null => None,
                    V::Integer(score) => Some(score),
                    _ => return Err(undecodable()),
                };
                Ok(Self {
                    id,
                    label,
                    score,
                    ratio,
                })
            }
            _ => Err(undecodable()),
        }
    }
}

/// Suite row with a two-column key and a blob.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    /// First key column.
    pub tenant: String,
    /// Second key column.
    pub sequence: i64,
    /// Blob column, never null.
    pub payload: Vec<u8>,
}

impl StorageRow for Pair {
    const TABLE: &'static str = "conformance_pairs";
    const COLUMNS: &'static [&'static str] = &["tenant", "sequence", "payload"];
    const KEY_COLUMNS: &'static [&'static str] = &["tenant", "sequence"];

    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Text(self.tenant.clone()),
            V::Integer(self.sequence),
            V::Blob(self.payload.clone()),
        ])
    }

    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 3]>::try_from(values) {
            Ok([V::Text(tenant), V::Integer(sequence), V::Blob(payload)]) => Ok(Self {
                tenant,
                sequence,
                payload,
            }),
            _ => Err(undecodable()),
        }
    }
}

fn undecodable() -> StorageError {
    StorageError::invalid(
        "STO.INVALID_VALUE",
        "stored values do not form the conformance row",
    )
}

/// Rows, filters and expected results shared by the async and the blocking
/// functions, so both assert the same results for the same stored rows.
#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) mod fixtures {
    use super::Item;
    use crate::{Condition, Filter, FilterOperator as Op, Order, StorageError, StorageValue as V};
    use std::num::NonZeroU32;

    /// A limit above every row count the suite stores.
    pub(crate) const ALL: NonZeroU32 = NonZeroU32::MIN.saturating_add(99);
    /// The limit of the bounded-read test.
    pub(crate) const THREE: NonZeroU32 = NonZeroU32::MIN.saturating_add(2);
    /// Message of the empty-table precondition.
    pub(crate) const NOT_EMPTY: &str = "a conformance function needs its table empty";

    pub(crate) fn item(id: i64, label: &str, score: Option<i64>) -> Item {
        Item {
            id,
            label: label.into(),
            score,
            ratio: 0.5,
        }
    }

    /// Five rows with the scores 10 to 50 and a sixth whose score is null.
    pub(crate) fn scored() -> Vec<Item> {
        vec![
            item(1, "a", Some(10)),
            item(2, "b", Some(20)),
            item(3, "c", Some(30)),
            item(4, "d", Some(40)),
            item(5, "e", Some(50)),
            item(6, "f", None),
        ]
    }

    /// A filter of one condition on the score column of [`Item`].
    pub(crate) fn score_is(operator: Op, scores: &[i64]) -> Result<Filter, StorageError> {
        let values = scores.iter().copied().map(V::Integer).collect();
        Filter::new(vec![Condition::new::<Item>("score", operator, values)?])
    }

    /// One filter per operator with the ids of [`scored`] that meet it, then the
    /// null comparison and the empty `In`, which no row meets.
    pub(crate) fn operator_cases() -> Result<Vec<(Filter, Vec<i64>)>, StorageError> {
        let null = Condition::new::<Item>("score", Op::Eq, vec![V::Null])?;
        Ok(vec![
            (score_is(Op::Eq, &[30])?, vec![3]),
            (score_is(Op::Lt, &[30])?, vec![1, 2]),
            (score_is(Op::Le, &[30])?, vec![1, 2, 3]),
            (score_is(Op::Gt, &[30])?, vec![4, 5]),
            (score_is(Op::Ge, &[30])?, vec![3, 4, 5]),
            (score_is(Op::In, &[10, 50, 99])?, vec![1, 5]),
            (score_is(Op::IsNull, &[])?, vec![6]),
            (score_is(Op::IsNotNull, &[])?, vec![1, 2, 3, 4, 5]),
            (Filter::new(vec![null])?, vec![]),
            (score_is(Op::In, &[])?, vec![]),
        ])
    }

    pub(crate) fn by(column: &str, descending: bool) -> Result<Order, StorageError> {
        Order::new::<Item>(column, descending)
    }

    pub(crate) fn ids(rows: &[Item]) -> Vec<i64> {
        rows.iter().map(|row| row.id).collect()
    }

    pub(crate) fn row_count(ids: &[i64]) -> u64 {
        u64::try_from(ids.len()).unwrap_or(u64::MAX)
    }
}

#[cfg(any(feature = "async", feature = "blocking"))]
pub(crate) mod memory {
    use super::StorageError;
    #[cfg(feature = "async")]
    use crate::{
        AtomicStorage, Storage, StorageQuery, Transaction, TransactionDriver, TransactionFuture,
        TransactionMode, TransactionSpec, validate_key,
    };
    use crate::{
        Condition, Filter, FilterOperator as Op, Order, RowDescription, StorageErrorKind,
        StorageRow, StorageValue as V, key_values, validate_row_type,
    };
    use std::{
        cmp::Ordering,
        num::NonZeroU32,
        sync::{
            Arc, Condvar, Mutex,
            atomic::{AtomicU64, AtomicUsize, Ordering as AtomicOrdering},
        },
        time::{Duration, Instant},
    };

    // Matches hexide_testing::HANG_GUARD. This public dev-only kit cannot depend
    // on a test helper; expiry means a hung gate, never a normal result.
    const GATE_HANG_GUARD: Duration = Duration::from_secs(1800);

    #[derive(Clone, Debug)]
    pub(crate) struct StoredRow {
        pub(crate) table: &'static str,
        pub(crate) columns: &'static [&'static str],
        pub(crate) keys: &'static [&'static str],
        pub(crate) values: Vec<V>,
    }

    #[derive(Default)]
    pub(crate) struct Database {
        pub(crate) rows: Mutex<Vec<StoredRow>>,
        revision: AtomicU64,
        forced_conflicts: AtomicUsize,
        next_gate: Mutex<Option<CommitGate>>,
    }

    /// In-memory async adapter used to exercise the public storage contract.
    #[derive(Clone, Default)]
    pub struct MemoryStorage {
        pub(crate) db: Arc<Database>,
    }

    impl MemoryStorage {
        /// Creates an empty independent store.
        pub fn new() -> Self {
            Self::default()
        }

        /// Makes the next commit report a serialization conflict.
        pub fn fail_next_commit_with_conflict(&self) {
            self.db
                .forced_conflicts
                .fetch_add(1, AtomicOrdering::SeqCst);
        }

        /// Holds the next commit until the returned gate is released.
        pub fn hold_commit(&self) -> CommitGate {
            let gate = CommitGate::default();
            *self.db.next_gate.lock().expect("memory gate lock poisoned") = Some(gate.clone());
            gate
        }

        pub(crate) fn consume_conflict(&self) -> bool {
            consume(&self.db.forced_conflicts)
        }

        pub(crate) fn snapshot(&self) -> Result<(Vec<StoredRow>, u64), StorageError> {
            let rows = self.db.rows.lock().map_err(|_| poisoned())?;
            let revision = self.db.revision.load(AtomicOrdering::SeqCst);
            Ok((rows.clone(), revision))
        }

        pub(crate) fn mark_changed(&self) {
            self.db.revision.fetch_add(1, AtomicOrdering::SeqCst);
        }

        pub(crate) fn commit_snapshot(
            &self,
            expected_revision: u64,
            rows: Vec<StoredRow>,
        ) -> Result<(), StorageError> {
            let gate = self.db.next_gate.lock().map_err(|_| poisoned())?.take();
            if let Some(gate) = gate {
                gate.park();
            }
            let mut current = self.db.rows.lock().map_err(|_| poisoned())?;
            if self.db.revision.load(AtomicOrdering::SeqCst) != expected_revision {
                return Err(conflict());
            }
            *current = rows;
            self.mark_changed();
            Ok(())
        }
    }

    #[derive(Clone, Default)]
    pub struct CommitGate {
        state: Arc<(Mutex<GateState>, Condvar)>,
    }

    #[derive(Default, Debug)]
    struct GateState {
        parked: bool,
        released: bool,
    }

    impl CommitGate {
        /// Waits until the commit reaches the gate.
        pub fn wait_parked(&self) {
            self.wait_for_gate(|state| state.parked);
        }

        fn wait_for_gate(&self, ready: fn(&GateState) -> bool) {
            let (lock, changed) = &*self.state;
            let mut state = lock.lock().expect("commit gate lock poisoned");
            let deadline = Instant::now() + GATE_HANG_GUARD;
            while !ready(&state) {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let (next, timeout) = changed
                    .wait_timeout(state, remaining)
                    .expect("commit gate lock poisoned");
                state = next;
                assert!(
                    !timeout.timed_out() || ready(&state),
                    "memory commit gate hung for {GATE_HANG_GUARD:?}; captured {state:?}"
                );
            }
        }

        /// Allows the parked commit to finish.
        pub fn release(&self) {
            let (lock, changed) = &*self.state;
            let mut state = lock.lock().expect("commit gate lock poisoned");
            state.released = true;
            changed.notify_all();
        }

        fn park(&self) {
            let (lock, changed) = &*self.state;
            let mut state = lock.lock().expect("commit gate lock poisoned");
            state.parked = true;
            changed.notify_all();
            drop(state);
            self.wait_for_gate(|state| state.released);
        }
    }

    #[cfg(feature = "async")]
    impl<T: StorageRow> Storage<T> for MemoryStorage {
        async fn read(&self, key: &[V]) -> Result<Option<T>, StorageError> {
            validate_key::<T>(key)?;
            let rows = self.db.rows.lock().map_err(|_| poisoned())?;
            rows.iter()
                .find(|row| row.table == T::TABLE && row_key(row) == key)
                .map(|row| T::decode(row.values.clone()))
                .transpose()
        }

        async fn read_all(&self) -> Result<Vec<T>, StorageError> {
            validate_row_type::<T>()?;
            let rows = self.db.rows.lock().map_err(|_| poisoned())?;
            rows.iter()
                .filter(|row| row.table == T::TABLE)
                .map(|row| T::decode(row.values.clone()))
                .collect()
        }

        async fn write(&self, value: &T) -> Result<(), StorageError> {
            let stored = stored_row::<T>(value)?;
            let mut rows = self.db.rows.lock().map_err(|_| poisoned())?;
            upsert(&mut rows, stored);
            self.mark_changed();
            Ok(())
        }
    }

    #[cfg(feature = "async")]
    impl<T: StorageRow> StorageQuery<T> for MemoryStorage {
        async fn read_where(
            &self,
            filter: &Filter,
            order: &Order,
            limit: NonZeroU32,
        ) -> Result<Vec<T>, StorageError> {
            filter.validate::<T>()?;
            order.validate::<T>()?;
            let rows = self.db.rows.lock().map_err(|_| poisoned())?;
            select::<T>(&rows, filter, order, limit)
        }

        async fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
            filter.validate::<T>()?;
            let rows = self.db.rows.lock().map_err(|_| poisoned())?;
            Ok(rows
                .iter()
                .filter(|row| row.table == T::TABLE && matches_filter(row, filter))
                .count() as u64)
        }

        async fn delete(&self, key: &[V]) -> Result<bool, StorageError> {
            validate_key::<T>(key)?;
            let mut rows = self.db.rows.lock().map_err(|_| poisoned())?;
            if let Some(index) = rows
                .iter()
                .position(|row| row.table == T::TABLE && row_key(row) == key)
            {
                rows.remove(index);
                self.mark_changed();
                Ok(true)
            } else {
                Ok(false)
            }
        }
    }

    #[cfg(feature = "async")]
    impl AtomicStorage for MemoryStorage {
        async fn transaction<R, F>(
            &self,
            spec: &TransactionSpec,
            mut producer: F,
        ) -> Result<R, StorageError>
        where
            R: Send,
            F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
        {
            let mut attempts = 0;
            loop {
                let (mut working, revision) = self.snapshot()?;
                let (result, aborted) = {
                    let mut driver = MemoryDriver { rows: &mut working };
                    let result = {
                        let mut tx = Transaction::new(&mut driver, spec.mode());
                        let produced = producer(&mut tx).await;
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
                if self.consume_conflict() {
                    attempts += 1;
                    if attempts < 5 {
                        continue;
                    }
                    return Err(conflict());
                }
                match self.commit_snapshot(revision, working) {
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

    #[cfg(feature = "async")]
    struct MemoryDriver<'a> {
        rows: &'a mut Vec<StoredRow>,
    }

    #[cfg(feature = "async")]
    impl TransactionDriver for MemoryDriver<'_> {
        fn transaction_aborted(&self, error: &StorageError) -> bool {
            error.kind() == StorageErrorKind::Conflict
        }

        fn read<'a>(
            &'a mut self,
            row: RowDescription,
            key: &'a [V],
        ) -> TransactionFuture<'a, Option<Vec<V>>> {
            let result = self
                .rows
                .iter()
                .find(|stored| stored.table == row.table && row_key(stored) == key)
                .map(|stored| stored.values.clone());
            Box::pin(async move { Ok(result) })
        }

        fn write<'a>(
            &'a mut self,
            row: RowDescription,
            values: Vec<V>,
        ) -> TransactionFuture<'a, ()> {
            let stored = StoredRow {
                table: row.table,
                columns: row.columns,
                keys: row.key_columns,
                values,
            };
            upsert(self.rows, stored);
            Box::pin(async { Ok(()) })
        }

        fn insert<'a>(
            &'a mut self,
            row: RowDescription,
            values: Vec<V>,
        ) -> TransactionFuture<'a, ()> {
            let stored = StoredRow {
                table: row.table,
                columns: row.columns,
                keys: row.key_columns,
                values,
            };
            if self.rows.iter().any(|existing| same_key(existing, &stored)) {
                return Box::pin(async { Err(constraint()) });
            }
            self.rows.push(stored);
            Box::pin(async { Ok(()) })
        }

        fn read_where<'a>(
            &'a mut self,
            row: RowDescription,
            filter: &'a Filter,
            order: &'a Order,
            limit: NonZeroU32,
        ) -> TransactionFuture<'a, Vec<Vec<V>>> {
            let result = select_values(self.rows, row, filter, order, limit);
            Box::pin(async move { result })
        }

        fn count<'a>(
            &'a mut self,
            row: RowDescription,
            filter: &'a Filter,
        ) -> TransactionFuture<'a, u64> {
            let count = self
                .rows
                .iter()
                .filter(|stored| stored.table == row.table && matches_filter(stored, filter))
                .count() as u64;
            Box::pin(async move { Ok(count) })
        }
    }

    #[cfg(feature = "blocking")]
    pub(crate) fn poison_error() -> StorageError {
        poisoned()
    }

    pub(crate) fn stored_row<T: StorageRow>(value: &T) -> Result<StoredRow, StorageError> {
        validate_row_type::<T>()?;
        let values = value.encode()?;
        if values.len() != T::COLUMNS.len() {
            return Err(StorageError::invalid(
                "STO.INVALID_VALUE",
                "encoded value count differs from column count",
            ));
        }
        values.iter().try_for_each(V::validate)?;
        key_values(value)?;
        Ok(StoredRow {
            table: T::TABLE,
            columns: T::COLUMNS,
            keys: T::KEY_COLUMNS,
            values,
        })
    }

    pub(crate) fn row_key(row: &StoredRow) -> Vec<V> {
        row.keys
            .iter()
            .filter_map(|key| {
                row.columns
                    .iter()
                    .position(|column| column == key)
                    .map(|index| row.values[index].clone())
            })
            .collect()
    }

    pub(crate) fn same_key(left: &StoredRow, right: &StoredRow) -> bool {
        left.table == right.table && row_key(left) == row_key(right)
    }

    pub(crate) fn upsert(rows: &mut Vec<StoredRow>, row: StoredRow) {
        if let Some(index) = rows.iter().position(|existing| same_key(existing, &row)) {
            rows[index] = row;
        } else {
            rows.push(row);
        }
    }

    pub(crate) fn select<T: StorageRow>(
        rows: &[StoredRow],
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        let description = RowDescription {
            table: T::TABLE,
            columns: T::COLUMNS,
            key_columns: T::KEY_COLUMNS,
        };
        select_values(rows, description, filter, order, limit)?
            .into_iter()
            .map(T::decode)
            .collect()
    }

    pub(crate) fn select_values(
        rows: &[StoredRow],
        row: RowDescription,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<Vec<V>>, StorageError> {
        let order_index = row
            .columns
            .iter()
            .position(|column| *column == order.column())
            .ok_or_else(|| {
                StorageError::invalid(
                    "STO.UNKNOWN_COLUMN",
                    "column is absent from the row description",
                )
            })?;
        let mut found: Vec<&StoredRow> = rows
            .iter()
            .filter(|stored| stored.table == row.table && matches_filter(stored, filter))
            .collect();
        found.sort_by(|left, right| {
            let primary = compare(&left.values[order_index], &right.values[order_index])
                .unwrap_or(Ordering::Equal);
            let primary = if order.is_descending() {
                primary.reverse()
            } else {
                primary
            };
            primary.then_with(|| key_order(&row_key(left), &row_key(right)))
        });
        Ok(found
            .into_iter()
            .take(limit.get() as usize)
            .map(|stored| stored.values.clone())
            .collect())
    }

    pub(crate) fn matches_filter(row: &StoredRow, filter: &Filter) -> bool {
        filter
            .conditions()
            .iter()
            .all(|condition| matches_condition(row, condition))
    }

    fn matches_condition(row: &StoredRow, condition: &Condition) -> bool {
        let Some(index) = row
            .columns
            .iter()
            .position(|column| *column == condition.column())
        else {
            return false;
        };
        let value = &row.values[index];
        match condition.operator() {
            Op::IsNull => matches!(value, V::Null),
            Op::IsNotNull => !matches!(value, V::Null),
            Op::Eq => condition.values().first().is_some_and(|other| {
                !matches!(value, V::Null) && compare(value, other) == Some(Ordering::Equal)
            }),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                !matches!(value, V::Null)
                    && condition.values().first().is_some_and(|other| {
                        compare(value, other).is_some_and(|ordering| match condition.operator() {
                            Op::Lt => ordering.is_lt(),
                            Op::Le => !ordering.is_gt(),
                            Op::Gt => ordering.is_gt(),
                            Op::Ge => !ordering.is_lt(),
                            _ => false,
                        })
                    })
            }
            Op::In => condition.values().iter().any(|other| {
                !matches!(value, V::Null) && compare(value, other) == Some(Ordering::Equal)
            }),
        }
    }

    fn compare(left: &V, right: &V) -> Option<Ordering> {
        match (left, right) {
            (V::Null, V::Null) => Some(Ordering::Equal),
            (V::Null, _) => Some(Ordering::Less),
            (_, V::Null) => Some(Ordering::Greater),
            (V::Integer(a), V::Integer(b)) => Some(a.cmp(b)),
            (V::Real(a), V::Real(b)) => a.partial_cmp(b),
            (V::Text(a), V::Text(b)) => Some(a.as_bytes().cmp(b.as_bytes())),
            (V::Blob(a), V::Blob(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }

    fn key_order(left: &[V], right: &[V]) -> Ordering {
        left.iter()
            .zip(right)
            .map(|(a, b)| compare(a, b).unwrap_or(Ordering::Equal))
            .find(|ordering| *ordering != Ordering::Equal)
            .unwrap_or_else(|| left.len().cmp(&right.len()))
    }

    fn consume(counter: &AtomicUsize) -> bool {
        let mut current = counter.load(AtomicOrdering::SeqCst);
        loop {
            let Some(next) = current.checked_sub(1) else {
                return false;
            };
            match counter.compare_exchange(
                current,
                next,
                AtomicOrdering::SeqCst,
                AtomicOrdering::SeqCst,
            ) {
                Ok(_) => return true,
                Err(observed) => current = observed,
            }
        }
    }

    fn poisoned() -> StorageError {
        StorageError::new(
            StorageErrorKind::Other,
            "CONFORMANCE.POISONED",
            "memory store lock poisoned",
            false,
            "Recreate the conformance store.",
        )
    }
    pub(crate) fn constraint() -> StorageError {
        StorageError::new(
            StorageErrorKind::Constraint,
            "CONFORMANCE.DUPLICATE",
            "key already exists",
            false,
            "Use write to replace an existing row.",
        )
    }
    pub(crate) fn conflict() -> StorageError {
        StorageError::new(
            StorageErrorKind::Conflict,
            "CONFORMANCE.CONFLICT",
            "controlled commit conflict",
            true,
            "Retry the transaction.",
        )
    }

    #[cfg(all(test, feature = "async"))]
    mod tests {
        use super::*;
        use std::{
            pin::Pin,
            sync::Arc,
            task::{Context, Poll, Wake, Waker},
            thread,
        };

        struct Unparker(thread::Thread);
        impl Wake for Unparker {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
            fn wake_by_ref(self: &Arc<Self>) {
                self.0.unpark();
            }
        }

        fn block_on<F: Future>(future: F) -> F::Output {
            let waker = Waker::from(Arc::new(Unparker(thread::current())));
            let mut context = Context::from_waker(&waker);
            let mut future = Box::pin(future);
            loop {
                match Pin::as_mut(&mut future).poll(&mut context) {
                    Poll::Ready(value) => return value,
                    Poll::Pending => thread::park(),
                }
            }
        }

        #[test]
        fn async_double_passes_suite() {
            let _guard = hexide_testing::HangGuard::new();
            block_on(crate::conformance::run_async_suite(MemoryStorage::new)).unwrap();
        }

        #[test]
        fn async_forced_commit_conflict_restarts_the_producer() {
            let _guard = hexide_testing::HangGuard::new();
            use crate::conformance::{Item, fixtures::item};
            use crate::{AtomicStorage, Storage, TransactionMode, TransactionSpec};
            let storage = MemoryStorage::new();
            storage.fail_next_commit_with_conflict();
            let mut attempts = 0;
            let result = block_on(storage.transaction(
                &TransactionSpec::new("forced commit conflict", TransactionMode::ReadWrite),
                |tx| {
                    attempts += 1;
                    let attempt = attempts;
                    Box::pin(async move {
                        tx.write(&item(1, "retried", None)).await?;
                        Ok(attempt)
                    })
                },
            ))
            .unwrap();
            assert_eq!(result, 2);
            assert_eq!(attempts, 2);
            assert_eq!(storage.db.forced_conflicts.load(AtomicOrdering::SeqCst), 0);
            assert_eq!(
                block_on(Storage::<Item>::read_all(&storage)).unwrap(),
                [item(1, "retried", None)]
            );
        }

        #[test]
        fn async_gate_releases_a_held_commit() {
            let _guard = hexide_testing::HangGuard::new();
            use crate::conformance::{Item, fixtures::item};
            use crate::{AtomicStorage, TransactionMode, TransactionSpec};

            let storage = MemoryStorage::new();
            let gate = storage.hold_commit();
            let worker_storage = storage.clone();
            let worker = thread::spawn(move || {
                block_on(worker_storage.transaction(
                    &TransactionSpec::new("held commit", TransactionMode::ReadWrite),
                    |tx| Box::pin(async { tx.write(&item(1, "held", None)).await }),
                ))
            });
            gate.wait_parked();
            assert!(
                block_on(crate::Storage::<Item>::read_all(&storage))
                    .unwrap()
                    .is_empty()
            );
            gate.release();
            worker.join().unwrap().unwrap();
            assert_eq!(
                block_on(crate::Storage::<Item>::read_all(&storage))
                    .unwrap()
                    .len(),
                1
            );
        }

        #[test]
        fn async_conflicting_commit_retries_without_erasing_other_writer() {
            let _guard = hexide_testing::HangGuard::new();
            use crate::conformance::{Item, fixtures::item};
            use crate::{AtomicStorage, Storage, TransactionMode, TransactionSpec};
            use std::sync::atomic::Ordering;

            let storage = MemoryStorage::new();
            let gate = storage.hold_commit();
            let attempts = Arc::new(AtomicUsize::new(0));
            let worker_attempts = Arc::clone(&attempts);
            let worker_storage = storage.clone();
            let worker = thread::spawn(move || {
                block_on(worker_storage.transaction(
                    &TransactionSpec::new("parked writer", TransactionMode::ReadWrite),
                    move |tx| {
                        worker_attempts.fetch_add(1, Ordering::SeqCst);
                        let row = item(1, "parked", None);
                        Box::pin(async move { tx.write(&row).await })
                    },
                ))
            });
            gate.wait_parked();
            block_on(storage.transaction(
                &TransactionSpec::new("intervening writer", TransactionMode::ReadWrite),
                |tx| {
                    let row = item(2, "intervening", None);
                    Box::pin(async move { tx.write(&row).await })
                },
            ))
            .unwrap();
            gate.release();
            worker.join().unwrap().unwrap();

            let ids: Vec<_> = block_on(Storage::<Item>::read_all(&storage))
                .unwrap()
                .into_iter()
                .map(|row| row.id)
                .collect();
            assert_eq!(ids, [2, 1]);
            assert_eq!(attempts.load(Ordering::SeqCst), 2);
        }

        #[test]
        fn async_read_only_transaction_does_not_replace_concurrent_write() {
            let _guard = hexide_testing::HangGuard::new();
            use crate::conformance::{Item, fixtures::item};
            use crate::{AtomicStorage, Storage, TransactionMode, TransactionSpec};
            use std::sync::mpsc;

            let storage = MemoryStorage::new();
            let (started_tx, started_rx) = mpsc::sync_channel(0);
            let (release_tx, release_rx) = mpsc::sync_channel(0);
            let mut release_rx = Some(release_rx);
            let worker_storage = storage.clone();
            let worker = thread::spawn(move || {
                block_on(worker_storage.transaction(
                    &TransactionSpec::new("read-only observer", TransactionMode::ReadOnly),
                    move |_| {
                        started_tx.send(()).unwrap();
                        let release_rx = release_rx.take().unwrap();
                        Box::pin(async move {
                            hexide_testing::recv_guarded(
                                &release_rx,
                                &"memory transaction release",
                            );
                            Ok(())
                        })
                    },
                ))
            });
            hexide_testing::recv_guarded(&started_rx, &"memory transaction started");
            block_on(Storage::<Item>::write(
                &storage,
                &item(2, "intervening", None),
            ))
            .unwrap();
            release_tx.send(()).unwrap();
            worker.join().unwrap().unwrap();
            assert_eq!(
                block_on(Storage::<Item>::read_all(&storage))
                    .unwrap()
                    .into_iter()
                    .map(|row| row.id)
                    .collect::<Vec<_>>(),
                [2]
            );
        }
    }
}
