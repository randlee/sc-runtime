//! Bounded schedule queries and corrupt-row reporting.
use super::CronRow;
use super::adapter::{CronStorage, Value, finish_read, storage_error};
use crate::{
    CronError, Schedule, SchedulePage, ScheduleQuery, StoreError, StoreErrorKind, store_core,
};
use sc_storage::{StorageError, StorageRow, StorageValue, TransactionMode, TransactionSpec};
use std::num::NonZeroU32;

impl CronStorage {
    /// Lists active rows in creation order, skipping and reporting corrupt rows.
    ///
    /// # Errors
    /// Returns a storage failure.
    pub async fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        self.list_active_scoped(None).await
    }

    pub(crate) async fn list_active_scoped(
        &self,
        context: Option<&crate::StoreOperationContext>,
    ) -> Result<Vec<Schedule>, CronError> {
        self.check_ready(context)?;
        let result = self.list_active_inner().await;
        finish_read(context, result)
    }

    async fn list_active_inner(&self) -> Result<Vec<Schedule>, CronError> {
        let spec = TransactionSpec::new("cron list active", TransactionMode::ReadOnly);
        let result = self
            .adapter
            .transaction(&spec, &mut |tx| {
                Box::pin(async move {
                    let filter = store_core::active_filter()?;
                    let order = store_core::created_order()?;
                    let rows = tx
                        .read_where::<ScanRow>(&filter, &order, NonZeroU32::MAX)
                        .await?;
                    Ok(Box::new(rows) as Value)
                })
            })
            .await
            .map_err(storage_error)?;
        let rows = *result.downcast::<Vec<ScanRow>>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })?;
        let mut schedules = Vec::new();
        for row in rows {
            let id = row.0.first().and_then(|value| match value {
                StorageValue::Integer(id) => Some(*id),
                _ => None,
            });
            let name = row.0.get(2).and_then(|value| match value {
                StorageValue::Text(name) => Some(name.clone()),
                _ => None,
            });
            let decoded = CronRow::decode(row.0).map_err(|error| {
                CronError::from(
                    StoreError::new(StoreErrorKind::Corrupt, "corrupt schedule row")
                        .with_source(error),
                )
            });
            let schedule = decoded.and_then(store_core::schedule_from_row);
            match schedule {
                Ok(schedule) => schedules.push(schedule),
                Err(error) => self.warn_corrupt(id, name.as_deref(), &error),
            }
        }
        Ok(schedules)
    }

    fn warn_corrupt(&self, id: Option<i64>, name: Option<&str>, error: &CronError) {
        if let Some(id) = id {
            let mut warned = self
                .warned
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !warned.insert(id) {
                return;
            }
        }
        let logger = self
            .logger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut fields = serde_json::Map::new();
        fields.insert("error".into(), error.to_string().into());
        if let Some(id) = id {
            fields.insert("schedule_id".into(), id.into());
        }
        if let Some(name) = name {
            fields.insert("schedule_name".into(), name.into());
        }
        let event = crate::component_event(
            logger.service_name().clone(),
            "cron.store",
            "row.corrupt",
            sc_observability_types::Level::Warn,
            "failed",
            Some("CORRUPT_SCHEDULE_ROW"),
            fields,
        );
        crate::events::emit(&logger, event, None);
    }

    /// Reads one bounded page in ascending ID order.
    ///
    /// # Errors
    /// Returns an invalid query or storage failure.
    pub async fn query(&self, query: &ScheduleQuery) -> Result<SchedulePage, CronError> {
        self.query_scoped(query, None).await
    }

    pub(crate) async fn query_scoped(
        &self,
        query: &ScheduleQuery,
        context: Option<&crate::StoreOperationContext>,
    ) -> Result<SchedulePage, CronError> {
        self.check_ready(context)?;
        let limit = store_core::query_limit(query)?;
        let after = store_core::query_cursor(query)?;
        let filter = store_core::query_filter(query, after).map_err(storage_error)?;
        let order = store_core::id_order(false).map_err(storage_error)?;
        let spec = TransactionSpec::new("cron query", TransactionMode::ReadOnly);
        let result = self
            .adapter
            .transaction(&spec, &mut |tx| {
                let filter = filter.clone();
                let order = order.clone();
                Box::pin(async move {
                    tx.read_where::<CronRow>(&filter, &order, limit)
                        .await
                        .map(|rows| Box::new(rows) as Value)
                })
            })
            .await
            .map_err(storage_error);
        let result = finish_read(context, result)?;
        let mut rows = *result.downcast::<Vec<CronRow>>().map_err(|_| {
            StoreError::new(StoreErrorKind::Other, "transaction result type mismatch")
        })?;
        let more = rows.len() > query.limit as usize;
        if more {
            rows.pop();
        }
        let items: Vec<_> = rows
            .into_iter()
            .map(store_core::schedule_from_row)
            .collect::<Result<_, _>>()?;
        let next_after_id = if more {
            items.last().map(|row| row.id)
        } else {
            None
        };
        Ok(SchedulePage {
            items,
            next_after_id,
        })
    }
}

/// Defers typed decoding until after the scan, so one malformed row is isolated.
struct ScanRow(Vec<StorageValue>);

impl StorageRow for ScanRow {
    const TABLE: &'static str = CronRow::TABLE;
    const COLUMNS: &'static [&'static str] = CronRow::COLUMNS;
    const KEY_COLUMNS: &'static [&'static str] = CronRow::KEY_COLUMNS;

    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(self.0.clone())
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        Ok(Self(values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::adapter::{Adapter, Producer};
    use crate::store::ScheduleStore;
    use rusqlite::{Connection, types::ValueRef};
    use sc_storage::{
        Filter, FilterOperator, Order, RowDescription, StorageErrorKind, Transaction,
        TransactionDriver, TransactionFuture, TransactionSpec,
    };
    use std::sync::Arc;

    struct SqliteScanAdapter {
        connection: tokio::sync::Mutex<Connection>,
    }

    impl SqliteScanAdapter {
        fn open(path: &std::path::Path) -> Result<Self, rusqlite::Error> {
            Ok(Self {
                connection: tokio::sync::Mutex::new(Connection::open(path)?),
            })
        }
    }

    impl Adapter for SqliteScanAdapter {
        fn transaction<'a>(
            &'a self,
            spec: &'a TransactionSpec,
            producer: &'a mut Producer<'_>,
        ) -> TransactionFuture<'a, Value> {
            Box::pin(async move {
                let mut connection = self.connection.lock().await;
                let mut driver = SqliteScanDriver {
                    connection: &mut connection,
                };
                let mut transaction = Transaction::new(&mut driver, spec.mode());
                let result = producer(&mut transaction).await;
                transaction.finish(result)
            })
        }
    }

    struct SqliteScanDriver<'a> {
        connection: &'a mut Connection,
    }

    impl TransactionDriver for SqliteScanDriver<'_> {
        fn read<'a>(
            &'a mut self,
            _row: RowDescription,
            _key: &'a [StorageValue],
        ) -> TransactionFuture<'a, Option<Vec<StorageValue>>> {
            Box::pin(async { Err(unsupported("read")) })
        }

        fn write<'a>(
            &'a mut self,
            _row: RowDescription,
            _values: Vec<StorageValue>,
        ) -> TransactionFuture<'a, ()> {
            Box::pin(async { Err(unsupported("write")) })
        }

        fn insert<'a>(
            &'a mut self,
            _row: RowDescription,
            _values: Vec<StorageValue>,
        ) -> TransactionFuture<'a, ()> {
            Box::pin(async { Err(unsupported("insert")) })
        }

        fn read_where<'a>(
            &'a mut self,
            row: RowDescription,
            filter: &'a Filter,
            order: &'a Order,
            limit: std::num::NonZeroU32,
        ) -> TransactionFuture<'a, Vec<Vec<StorageValue>>> {
            Box::pin(async move {
                let conditions = filter
                    .conditions()
                    .iter()
                    .map(|condition| match condition.operator() {
                        FilterOperator::IsNull => {
                            Ok(format!("{} IS NULL", quote(condition.column())))
                        }
                        _ => Err(unsupported("filter operator")),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let predicates = if conditions.is_empty() {
                    String::new()
                } else {
                    format!(" WHERE {}", conditions.join(" AND "))
                };
                let order_by = std::iter::once(format!(
                    "{} {}",
                    quote(order.column()),
                    if order.is_descending() { "DESC" } else { "ASC" }
                ))
                .chain(
                    row.key_columns
                        .iter()
                        .filter(|column| **column != order.column())
                        .map(|column| format!("{} ASC", quote(column))),
                )
                .collect::<Vec<_>>()
                .join(", ");
                let sql = format!(
                    "SELECT {} FROM {}{} ORDER BY {order_by} LIMIT ?",
                    row.columns
                        .iter()
                        .map(|column| quote(column))
                        .collect::<Vec<_>>()
                        .join(", "),
                    quote(row.table),
                    predicates
                );
                let mut statement = self.connection.prepare(&sql).map_err(sqlite_error)?;
                let mut cursor = statement
                    .query([i64::from(limit.get())])
                    .map_err(sqlite_error)?;
                let mut rows = Vec::new();
                while let Some(row) = cursor.next().map_err(sqlite_error)? {
                    rows.push(
                        (0..row.as_ref().column_count())
                            .map(|index| storage_value(row.get_ref(index).map_err(sqlite_error)?))
                            .collect::<Result<_, _>>()?,
                    );
                }
                Ok(rows)
            })
        }

        fn count<'a>(
            &'a mut self,
            _row: RowDescription,
            _filter: &'a Filter,
        ) -> TransactionFuture<'a, u64> {
            Box::pin(async { Err(unsupported("count")) })
        }
    }

    fn unsupported(operation: &'static str) -> sc_storage::StorageError {
        sc_storage::StorageError::new(
            StorageErrorKind::Other,
            "TEST.SCAN_ONLY",
            format!("scan fixture does not support {operation}"),
            false,
            "Use only the ordered scan operation in this fixture.",
        )
    }

    fn sqlite_error(error: rusqlite::Error) -> sc_storage::StorageError {
        sc_storage::StorageError::new(
            StorageErrorKind::Other,
            "TEST.SQLITE_SCAN",
            "SQLite scan fixture failed",
            false,
            "Inspect the SQLite fixture and query.",
        )
        .with_source(error)
    }

    fn storage_value(value: ValueRef<'_>) -> Result<StorageValue, sc_storage::StorageError> {
        Ok(match value {
            ValueRef::Null => StorageValue::Null,
            ValueRef::Integer(value) => StorageValue::Integer(value),
            ValueRef::Real(value) => StorageValue::Real(value),
            ValueRef::Text(value) => StorageValue::Text(
                std::str::from_utf8(value)
                    .map_err(|error| sqlite_error(rusqlite::Error::Utf8Error(0, error)))?
                    .to_owned(),
            ),
            ValueRef::Blob(value) => StorageValue::Blob(value.to_vec()),
        })
    }

    fn quote(identifier: &str) -> String {
        format!("\"{}\"", identifier.replace('"', "\"\""))
    }

    #[tokio::test]
    async fn list_active_skips_a_real_sqlite_row_with_a_wrong_native_column_type() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("cron.db");
        let store =
            crate::SqliteScheduleStore::open(&path, crate::ScheduleLimits::default()).unwrap();
        let now = crate::Timestamp::from_datetime(chrono::Utc::now());
        for name in ["bad", "good"] {
            store
                .create(
                    &crate::NewSchedule {
                        spec: crate::ScheduleSpec::new(
                            name,
                            "* * * * *",
                            std::time::Duration::from_secs(60),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        jitter: std::time::Duration::ZERO,
                        next_run_at: now,
                    },
                    now,
                )
                .unwrap();
        }
        drop(store);
        Connection::open(&path)
            .unwrap()
            .execute(
                "UPDATE sc_cron_schedule SET timeout_ms = 'bad' WHERE name = 'bad'",
                [],
            )
            .unwrap();
        let adapter = SqliteScanAdapter::open(&path).unwrap();
        let store = CronStorage {
            adapter: Arc::new(adapter),
            limits: crate::ScheduleLimits::default(),
            logger: Arc::new(std::sync::Mutex::new(crate::noop_logger())),
            warned: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            quarantined: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };

        let schedules = store.list_active().await.unwrap();
        assert_eq!(schedules.len(), 1);
        assert_eq!(schedules[0].spec.name.as_str(), "good");
    }
}
