#![cfg(all(feature = "async", feature = "blocking"))]
#![cfg(test)]
//! Deterministic, test-owned implementation of the storage port.
use super::CronRow;
use sc_storage::{
    AtomicStorage, Condition, Filter, FilterOperator, Order, RowDescription, Storage, StorageError,
    StorageErrorKind, StorageQuery, StorageRow, StorageValue, Transaction, TransactionDriver,
    TransactionFuture, TransactionMode, TransactionSpec,
};
use std::{cmp::Ordering, num::NonZeroU32, sync::Arc};

#[derive(Clone, Default)]
pub(crate) struct TestAdapter {
    pub(crate) rows: Arc<tokio::sync::Mutex<Vec<Vec<StorageValue>>>>,
    sequence: Arc<tokio::sync::Mutex<Option<Vec<StorageValue>>>>,
    gates: Arc<std::sync::Mutex<[Option<Gate>; 7]>>,
    pub(crate) stop_attempts: Arc<std::sync::atomic::AtomicUsize>,
    pub(crate) writes: Arc<std::sync::atomic::AtomicUsize>,
    pub(crate) confirm_rollback: bool,
}
struct Gate {
    entered: tokio::sync::oneshot::Sender<()>,
    release: tokio::sync::oneshot::Receiver<()>,
}
impl TestAdapter {
    /// Hold the next transaction at a named stage until the test releases it.
    pub(crate) fn hold(
        &self,
        stage: usize,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, seen) = tokio::sync::oneshot::channel();
        let (release, wait) = tokio::sync::oneshot::channel();
        let previous = self.gates.lock().unwrap()[stage].replace(Gate {
            entered,
            release: wait,
        });
        assert!(previous.is_none(), "stage already held");
        (seen, release)
    }
    async fn gate(&self, stage: usize) -> bool {
        gate(&self.gates, stage).await
    }
}

async fn gate(gates: &std::sync::Mutex<[Option<Gate>; 7]>, stage: usize) -> bool {
    let gate = gates.lock().unwrap()[stage].take();
    if let Some(gate) = gate {
        let _ = gate.entered.send(());
        let _ = gate.release.await;
        true
    } else {
        false
    }
}
struct Driver {
    rows: Vec<Vec<StorageValue>>,
    sequence: Option<Vec<StorageValue>>,
    gates: Arc<std::sync::Mutex<[Option<Gate>; 7]>>,
    writes: Arc<std::sync::atomic::AtomicUsize>,
    stop_attempts: Arc<std::sync::atomic::AtomicUsize>,
}
fn compare(a: &StorageValue, b: &StorageValue) -> Ordering {
    match (a, b) {
        (StorageValue::Integer(a), StorageValue::Integer(b)) => a.cmp(b),
        (StorageValue::Text(a), StorageValue::Text(b)) => a.as_bytes().cmp(b.as_bytes()),
        (StorageValue::Null, StorageValue::Null) => Ordering::Equal,
        (StorageValue::Null, _) => Ordering::Less,
        (_, StorageValue::Null) => Ordering::Greater,
        _ => panic!("test adapter cannot compare incompatible values"),
    }
}
fn matches(row: &[StorageValue], desc: RowDescription, condition: &Condition) -> bool {
    let value = &row[desc
        .columns
        .iter()
        .position(|c| *c == condition.column())
        .expect("validated column")];
    let operand = condition.values().first();
    match condition.operator() {
        FilterOperator::IsNull => *value == StorageValue::Null,
        FilterOperator::IsNotNull => *value != StorageValue::Null,
        FilterOperator::Eq => operand.is_some_and(|v| {
            *value != StorageValue::Null && *v != StorageValue::Null && value == v
        }),
        FilterOperator::Gt => operand.is_some_and(|v| compare(value, v) == Ordering::Greater),
        FilterOperator::Ge => operand.is_some_and(|v| compare(value, v) != Ordering::Less),
        FilterOperator::Lt => operand.is_some_and(|v| compare(value, v) == Ordering::Less),
        FilterOperator::Le => operand.is_some_and(|v| compare(value, v) != Ordering::Greater),
        FilterOperator::In => condition.values().contains(value),
        _ => panic!("unsupported filter in test adapter"),
    }
}
impl TransactionDriver for Driver {
    fn read<'a>(
        &'a mut self,
        desc: RowDescription,
        key: &'a [StorageValue],
    ) -> TransactionFuture<'a, Option<Vec<StorageValue>>> {
        Box::pin(async move {
            if desc.table == "sc_cron_sequence" {
                Ok(self.sequence.clone())
            } else {
                Ok(self.rows.iter().find(|r| r[0] == key[0]).cloned())
            }
        })
    }
    fn write<'a>(
        &'a mut self,
        desc: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()> {
        Box::pin(async move {
            if desc.table == "sc_cron_sequence" {
                self.sequence = Some(values);
                return Ok(());
            }
            self.writes
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let ended = CronRow::COLUMNS
                .iter()
                .position(|name| *name == "ended_at")
                .expect("ended column");
            if values[ended] != StorageValue::Null {
                self.stop_attempts
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            if let Some(row) = self.rows.iter_mut().find(|r| r[0] == values[0]) {
                *row = values;
            } else {
                self.rows.push(values);
            }
            gate(&self.gates, 3).await;
            Ok(())
        })
    }
    fn insert<'a>(
        &'a mut self,
        _: RowDescription,
        values: Vec<StorageValue>,
    ) -> TransactionFuture<'a, ()> {
        Box::pin(async move {
            self.writes
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.rows.iter().any(|row| row[0] == values[0]) {
                return Err(StorageError::new(
                    StorageErrorKind::Constraint,
                    "TEST.DUPLICATE",
                    "duplicate key",
                    false,
                    "Use a new key.",
                ));
            }
            self.rows.push(values);
            gate(&self.gates, 3).await;
            Ok(())
        })
    }
    fn read_where<'a>(
        &'a mut self,
        desc: RowDescription,
        filter: &'a Filter,
        order: &'a Order,
        limit: NonZeroU32,
    ) -> TransactionFuture<'a, Vec<Vec<StorageValue>>> {
        Box::pin(async move {
            let mut rows: Vec<_> = self
                .rows
                .iter()
                .filter(|r| filter.conditions().iter().all(|c| matches(r, desc, c)))
                .cloned()
                .collect();
            let column = desc
                .columns
                .iter()
                .position(|c| *c == order.column())
                .expect("validated column");
            rows.sort_by(|a, b| {
                let primary = compare(&a[column], &b[column]);
                let primary = if order.is_descending() {
                    primary.reverse()
                } else {
                    primary
                };
                primary.then_with(|| compare(&a[0], &b[0]))
            });
            rows.truncate(limit.get() as usize);
            gate(&self.gates, 6).await;
            Ok(rows)
        })
    }
    fn count<'a>(
        &'a mut self,
        desc: RowDescription,
        filter: &'a Filter,
    ) -> TransactionFuture<'a, u64> {
        Box::pin(async move {
            Ok(self
                .rows
                .iter()
                .filter(|r| filter.conditions().iter().all(|c| matches(r, desc, c)))
                .count() as u64)
        })
    }
}
impl AtomicStorage for TestAdapter {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        mut producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        self.gate(0).await;
        if self.gate(5).await {
            return Err(StorageError::new(
                StorageErrorKind::Unavailable,
                "TEST.READ",
                "provider failed",
                false,
                "Retry.",
            )
            .with_source(std::io::Error::other("PRIVATE_CAUSE_CANARY")));
        }
        let mut rows = self.rows.lock().await;
        let mut sequence = self.sequence.lock().await;
        let mut driver = Driver {
            rows: rows.clone(),
            sequence: sequence.clone(),
            gates: self.gates.clone(),
            writes: self.writes.clone(),
            stop_attempts: self.stop_attempts.clone(),
        };
        let mut tx = Transaction::new(&mut driver, spec.mode());
        let result = producer(&mut tx).await;
        let value = tx.finish(result).map_err(|cause| {
            if self.confirm_rollback {
                StorageError::new(
                    StorageErrorKind::RolledBack,
                    "TEST.ROLLBACK",
                    "test adapter rolled back",
                    false,
                    "inspect cause",
                )
                .with_source(cause)
            } else {
                cause
            }
        })?;
        self.gate(1).await;
        if spec.mode() == TransactionMode::ReadWrite {
            *rows = driver.rows;
            *sequence = driver.sequence;
        }
        drop(sequence);
        drop(rows);
        if self.gate(2).await {
            return Err(StorageError::new(
                StorageErrorKind::Unavailable,
                "TEST.LOST_REPLY",
                "committed reply lost",
                false,
                "Inspect state.",
            )
            .with_source(std::io::Error::other("CANCELLED_PROVIDER_CAUSE_CANARY")));
        }
        self.gate(4).await;
        Ok(value)
    }
}
impl Storage<CronRow> for TestAdapter {
    async fn read(&self, key: &[StorageValue]) -> Result<Option<CronRow>, StorageError> {
        let key = key.to_vec();
        self.transaction(
            &TransactionSpec::new("test read", TransactionMode::ReadOnly),
            |tx| {
                let key = key.clone();
                Box::pin(async move { tx.read::<CronRow>(&key).await })
            },
        )
        .await
    }
    async fn read_all(&self) -> Result<Vec<CronRow>, StorageError> {
        let rows = self.rows.lock().await.clone();
        rows.into_iter().map(CronRow::decode).collect()
    }
    async fn write(&self, row: &CronRow) -> Result<(), StorageError> {
        let row = row.clone();
        self.transaction(
            &TransactionSpec::new("test write", TransactionMode::ReadWrite),
            |tx| {
                let row = row.clone();
                Box::pin(async move { tx.write(&row).await })
            },
        )
        .await
    }
}
impl StorageQuery<CronRow> for TestAdapter {
    async fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<CronRow>, StorageError> {
        let filter = filter.clone();
        let order = order.clone();
        self.transaction(
            &TransactionSpec::new("test query", TransactionMode::ReadOnly),
            |tx| {
                let filter = filter.clone();
                let order = order.clone();
                Box::pin(async move { tx.read_where::<CronRow>(&filter, &order, limit).await })
            },
        )
        .await
    }
    async fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        let filter = filter.clone();
        self.transaction(
            &TransactionSpec::new("test count", TransactionMode::ReadOnly),
            |tx| {
                let filter = filter.clone();
                Box::pin(async move { tx.count::<CronRow>(&filter).await })
            },
        )
        .await
    }
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        let mut rows = self.rows.lock().await;
        let before = rows.len();
        rows.retain(|r| r[0] != key[0]);
        Ok(rows.len() != before)
    }
}
