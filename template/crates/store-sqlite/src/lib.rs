//! SQLite widget store backed by the application's shared database.

use std::{num::NonZeroU32, sync::Arc};
#[cfg(test)]
use std::path::PathBuf;
use schema::{EngineStore, RowRecord, StoreTarget, TableName, check_read_limit, check_write_limit};
use sc_runtime_db_sqlite::{SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent};
use sc_storage::{AtomicStorage, Filter, Order, Storage, StorageError, StorageErrorKind, StorageQuery, StorageRow, StorageValue, TransactionMode, TransactionSpec};

#[doc(inline)]
pub use schema::{OpenConfig, StoreCode, StoreError, WidgetId, WidgetRow};

const WIDGETS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS widgets (id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL);";

/// Applies the application's tables and any enabled component tables.
pub fn apply_schema(database: &SharedDb, component_tables: &[&str]) -> Result<(), StorageError> {
    database.apply_schema(WIDGETS_SCHEMA)?;
    component_tables.iter().try_for_each(|table| database.apply_schema(table))
}

#[derive(Debug, Clone)]
pub struct Store {
    db: SharedDb,
    #[cfg(test)]
    path: PathBuf,
}

struct LogSqlite;
impl SqliteObservability for LogSqlite {
    fn emit(&self, event: SqliteObservabilityEvent) -> Result<(), StorageError> {
        tracing::warn!(action = event.action, outcome = event.outcome.as_str(), message = %event.message, code = ?event.error_code, "sqlite storage event");
        Ok(())
    }
}

#[derive(Clone)]
struct WidgetData { id: String, name: String }
impl StorageRow for WidgetData {
    const TABLE: &'static str = "widgets";
    const COLUMNS: &'static [&'static str] = &["id", "name"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![StorageValue::Text(self.id.clone()), StorageValue::Text(self.name.clone())])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Text(id), StorageValue::Text(name)] => Ok(Self { id: id.clone(), name: name.clone() }),
            _ => Err(StorageError::new(StorageErrorKind::Other, "WIDGET.INVALID_ROW", "invalid widget columns", false, "Inspect the stored widget row.")),
        }
    }
}
fn map_error(fallback: StoreCode, error: StorageError) -> StoreError {
    let code = match error.kind() {
        StorageErrorKind::RolledBack => std::error::Error::source(&error)
            .and_then(|source| source.downcast_ref::<StorageError>())
            .map_or(fallback, |source| map_error(fallback, source.clone()).code),
        StorageErrorKind::Constraint | StorageErrorKind::Conflict => StoreCode::Conflict,
        StorageErrorKind::Timeout | StorageErrorKind::Unavailable | StorageErrorKind::Closed => StoreCode::Unavailable,
        _ => fallback,
    };
    StoreError::new(code, error.to_string())
}
impl EngineStore for Store {
    fn open(cfg: &OpenConfig) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
        Self::connect(cfg)
    }
    async fn read_rows(&self, table: &TableName) -> Result<Vec<RowRecord>, StoreError> {
        table.require_widgets()?;
        self.read_widget_rows().await
    }
    async fn write_rows(&self, table: &TableName, rows: &[RowRecord]) -> Result<(), StoreError> {
        table.require_widgets()?;
        check_write_limit(rows)?;
        self.write_widget_rows(rows).await
    }
}

/// Opens the application SQLite database and applies its widget schema.
pub async fn open(config: &OpenConfig) -> Result<Store, StoreError> { Store::connect(config).await }
/// Inserts a widget with a new identifier.
pub async fn insert_widget(store: &Store, name: &str) -> Result<WidgetRow, StoreError> {
    let row = WidgetData { id: uuid::Uuid::new_v4().simple().to_string(), name: name.to_owned() };
    let spec = TransactionSpec::new("insert-widget", TransactionMode::ReadWrite);
    store.db.transaction(&spec, |tx| { let row = row.clone(); Box::pin(async move { tx.insert(&row).await }) }).await.map_err(|e| map_error(StoreCode::Query, e))?;
    Ok(WidgetRow { id: WidgetId::from_column(row.id), name: row.name })
}
/// Reads a widget by identifier.
pub async fn get_widget(store: &Store, id: impl AsRef<str>) -> Result<Option<WidgetRow>, StoreError> {
    let row = <SharedDb as Storage<WidgetData>>::read(&store.db, &[StorageValue::Text(id.as_ref().to_owned())]).await.map_err(|e| map_error(StoreCode::Query, e))?;
    Ok(row.map(|row| WidgetRow { id: WidgetId::from_column(row.id), name: row.name }))
}
/// Deletes a widget by identifier.
pub async fn delete_widget(store: &Store, id: &str) -> Result<bool, StoreError> {
    <SharedDb as StorageQuery<WidgetData>>::delete(&store.db, &[StorageValue::Text(id.to_owned())]).await.map_err(|e| map_error(StoreCode::Query, e))
}
/// Checks that the widget table can be queried.
pub async fn probe(store: &Store) -> Result<(), StoreError> {
    let filter = Filter::new(Vec::new()).map_err(|e| map_error(StoreCode::Query, e))?;
    <SharedDb as StorageQuery<WidgetData>>::count(&store.db, &filter).await.map(|_| ()).map_err(|e| map_error(StoreCode::Query, e))
}

impl Store {
    /// Shares the application database with the scheduler.
    pub fn database(&self) -> SharedDb { self.db.clone() }
    async fn connect(config: &OpenConfig) -> Result<Self, StoreError> {
        let StoreTarget::SqlitePath(path) = &config.target else {
            return Err(StoreError::new(StoreCode::Connection, "sqlite OpenConfig must be a filesystem path, not a database URL"));
        };
        let database_path = path.clone();
        let db = tokio::task::spawn_blocking(move || {
            let db = SharedDb::new(database_path, Arc::new(LogSqlite), SharedReadPoolConfig::default())?;
            apply_schema(&db, &[])?;
            Ok::<_, StorageError>(db)
        }).await.map_err(|e| StoreError::new(StoreCode::Connection, e.to_string()))?
          .map_err(|e| map_error(StoreCode::Connection, e))?;
        Ok(Self { db, #[cfg(test)] path: path.clone() })
    }
    async fn read_widget_rows(&self) -> Result<Vec<RowRecord>, StoreError> {
        let rows = StorageQuery::<WidgetData>::read_where(
            &self.db,
            &Filter::new(Vec::new()).map_err(|e| map_error(StoreCode::Query, e))?,
            &Order::new::<WidgetData>("id", false).map_err(|e| map_error(StoreCode::Query, e))?,
            NonZeroU32::new(schema::MAX_PAIRING_ROWS as u32 + 1)
                .ok_or_else(|| StoreError::new(StoreCode::Query, "pairing read limit must be nonzero"))?,
        )
        .await
        .map_err(|e| map_error(StoreCode::Query, e))?;
        check_read_limit(&TableName::widgets(), rows.len())?;
        rows.into_iter().map(|row| schema::widget_record_from_columns(row.id, row.name)).collect()
    }
    async fn write_widget_rows(&self, rows: &[RowRecord]) -> Result<(), StoreError> {
        let values = rows.iter().map(|row| {
            if row.table != schema::WIDGETS_TABLE { return Err(StoreError::new(StoreCode::Query, "row table does not match the destination table")); }
            let value = schema::widget_from_payload(&row.payload)?;
            Ok(WidgetData { id: value.id.as_str().to_owned(), name: value.name })
        }).collect::<Result<Vec<_>, StoreError>>()?;
        let spec = TransactionSpec::new("write-widget-rows", TransactionMode::ReadWrite);
        self.db.transaction(&spec, |tx| { let values = values.clone(); Box::pin(async move { for row in &values { tx.write(row).await?; } Ok(()) }) }).await.map_err(|e| map_error(StoreCode::Query, e))
    }
    #[cfg(test)]
    async fn count_widgets(&self) -> Result<i64, StoreError> {
        let filter = sc_storage::Filter::new(Vec::new()).map_err(|e| map_error(StoreCode::Query, e))?;
        <SharedDb as StorageQuery<WidgetData>>::count(&self.db, &filter).await.map(|n| n as i64).map_err(|e| map_error(StoreCode::Query, e))
    }
    #[cfg(test)]
    async fn journal_mode(&self) -> Result<String, StoreError> {
        let db = rusqlite::Connection::open(&self.path).map_err(|e| StoreError::new(StoreCode::Query, e.to_string()))?;
        db.query_row("PRAGMA journal_mode", [], |row| row.get(0)).map_err(|e| StoreError::new(StoreCode::Query, e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use schema::MAX_PAIRING_ROWS;
    use schema::MAX_ROW_PAYLOAD_BYTES;

    fn db_url(dir: &std::path::Path) -> String {
        dir.join("widgets.db").to_string_lossy().into_owned()
    }

    async fn empty() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = open(&OpenConfig::sqlite(db_url(dir.path())))
            .await
            .expect("open");
        (dir, store)
    }

    #[tokio::test]
    async fn delete_widget_removes_only_the_requested_row_and_is_idempotent() {
        let (_dir, store) = empty().await;
        let first = insert_widget(&store, "first").await.expect("first");
        let second = insert_widget(&store, "second").await.expect("second");
        assert!(
            delete_widget(&store, first.id.as_str())
                .await
                .expect("delete")
        );
        assert!(
            get_widget(&store, first.id.as_str())
                .await
                .expect("get")
                .is_none()
        );
        assert!(
            get_widget(&store, second.id.as_str())
                .await
                .expect("get")
                .is_some()
        );
        assert!(
            !delete_widget(&store, first.id.as_str())
                .await
                .expect("delete again")
        );
    }

    #[tokio::test]
    async fn empty_database_migrates_and_uses_wal() {
        let (_dir, store) = empty().await;
        let mode = store.journal_mode().await.expect("journal");
        assert_eq!(mode, "wal");
        assert_eq!(store.count_widgets().await.expect("count"), 0);
    }

    #[tokio::test]
    async fn concurrent_inserts_do_not_lock() {
        let (dir, store) = empty().await;
        let second = Store::open(&OpenConfig::sqlite(db_url(dir.path())))
            .await
            .expect("second connection pool");
        for round in 0..50 {
            let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(2));
            let first_start = std::sync::Arc::clone(&barrier);
            let second_start = std::sync::Arc::clone(&barrier);
            let first_insert = async {
                first_start.wait().await;
                insert_widget(&store, &format!("widget-first-{round}")).await
            };
            let second_insert = async {
                second_start.wait().await;
                insert_widget(&second, &format!("widget-second-{round}"))
                    .await
            };
            let (first, second) = tokio::join!(first_insert, second_insert);
            assert!(!first.expect("first insert").id.is_empty());
            assert!(!second.expect("second insert").id.is_empty());
        }
        assert_eq!(store.count_widgets().await.expect("count"), 100);
    }

    #[tokio::test]
    async fn engine_store_round_trips_widget_rows() {
        let (dir, _) = empty().await;
        let store = <Store as EngineStore>::open(&OpenConfig::sqlite(db_url(dir.path())))
            .await
            .expect("trait open");
        let written = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), &[written])
            .await
            .expect("write");
        let rows = store.read_rows(&TableName::widgets()).await.expect("read");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].table, schema::WIDGETS_TABLE);
        let payload: serde_json::Value =
            serde_json::from_slice(&rows[0].payload).expect("json object");
        assert_eq!(payload["id"], "abc");
        assert_eq!(payload["name"], "bolt");
        let loaded = get_widget(&store, WidgetId::from_column("abc"))
            .await
            .expect("get");
        assert_eq!(loaded.expect("row").id.as_str(), "abc");
        let upper = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"ABC","name":"nut"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), &[upper])
            .await
            .expect("case-distinct id");
        assert_eq!(store.count_widgets().await.expect("count"), 2);
        let loaded = get_widget(&store, WidgetId::from_column("abc"))
            .await
            .expect("get");
        assert_eq!(loaded.expect("row").id.as_str(), "abc");
    }

    #[tokio::test]
    async fn read_widget_rows_accepts_the_limit_and_rejects_one_more() {
        let (_dir, store) = empty().await;
        let mut connection = rusqlite::Connection::open(&store.path).expect("seed connection");
        let transaction = connection.transaction().expect("seed transaction");
        for id in 0..MAX_PAIRING_ROWS {
            transaction
                .execute(
                    "INSERT INTO widgets (id, name) VALUES (?1, ?2)",
                    rusqlite::params![format!("widget-{id:05}"), "bounded"],
                )
                .expect("seed row");
        }
        transaction.commit().expect("commit seed rows");

        let rows = store.read_widget_rows().await.expect("exact limit");
        assert_eq!(rows.len(), MAX_PAIRING_ROWS);

        connection
            .execute(
                "INSERT INTO widgets (id, name) VALUES (?1, ?2)",
                rusqlite::params!["widget-overflow", "bounded"],
            )
            .expect("seed overflow row");
        let error = store
            .read_widget_rows()
            .await
            .expect_err("limit plus one");
        assert_eq!(error.code, StoreCode::Query);
    }

    #[tokio::test]
    async fn failed_write_rolls_back() {
        let (_dir, store) = empty().await;
        let good = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
        };
        let bad = RowRecord {
            table: TableName::widgets(),
            payload: b"not-json".to_vec(),
        };
        let err = store
            .write_rows(&TableName::widgets(), &[good, bad])
            .await
            .expect_err("bad payload");
        assert_eq!(err.code, StoreCode::Query);
        assert!(err.to_string().starts_with("Query:"));
        assert!(std::error::Error::source(&err).is_none());
        assert!(!err.is_retryable());
        let rows = store.read_rows(&TableName::widgets()).await.expect("read");
        assert!(rows.is_empty());
    }

    #[test]
    fn rolled_back_errors_keep_constraint_and_timeout_classification() {
        for (cause_kind, expected) in [
            (StorageErrorKind::Constraint, StoreCode::Conflict),
            (StorageErrorKind::Timeout, StoreCode::Unavailable),
        ] {
            let cause = StorageError::new(
                cause_kind,
                "TEST.CAUSE",
                "original operation failed",
                false,
                "inspect the operation",
            );
            let rolled_back = StorageError::new(
                StorageErrorKind::RolledBack,
                "TEST.ROLLBACK",
                "transaction rolled back",
                false,
                "retry only after inspecting the cause",
            )
            .with_source(cause);
            assert_eq!(map_error(StoreCode::Query, rolled_back).code, expected);
        }
    }

    #[tokio::test]
    async fn second_write_replaces_rows() {
        let (_dir, store) = empty().await;
        let row = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), std::slice::from_ref(&row))
            .await
            .expect("first");
        let replaced = RowRecord {
            table: TableName::widgets(),
            payload: br#"{"id":"abc","name":"nut"}"#.to_vec(),
        };
        store
            .write_rows(&TableName::widgets(), std::slice::from_ref(&replaced))
            .await
            .expect("replace");
        let rows = store.read_rows(&TableName::widgets()).await.expect("read");
        assert_eq!(rows.len(), 1);
        let payload: serde_json::Value = serde_json::from_slice(&rows[0].payload).expect("json");
        assert_eq!(payload["name"], "nut");
    }

    #[tokio::test]
    async fn unknown_table_is_not_found() {
        let (_dir, store) = empty().await;
        let err = store
            .read_rows(&TableName::new("missing").expect("table"))
            .await
            .expect_err("missing");
        assert_eq!(err.code, StoreCode::NotFound);
        let err = store
            .write_rows(&TableName::new("missing").expect("table"), &[])
            .await
            .expect_err("missing write");
        assert_eq!(err.code, StoreCode::NotFound);
    }

    #[tokio::test]
    async fn oversized_batch_and_payload_are_rejected() {
        let (_dir, store) = empty().await;
        let too_many = vec![
            RowRecord {
                table: TableName::widgets(),
                payload: br#"{"id":"abc","name":"bolt"}"#.to_vec(),
            };
            MAX_PAIRING_ROWS + 1
        ];
        let err = store
            .write_rows(&TableName::widgets(), &too_many)
            .await
            .expect_err("batch");
        assert_eq!(err.code, StoreCode::Query);
        assert_eq!(store.count_widgets().await.expect("count"), 0);

        let huge = RowRecord {
            table: TableName::widgets(),
            payload: vec![b'x'; MAX_ROW_PAYLOAD_BYTES + 1],
        };
        let err = store
            .write_rows(&TableName::widgets(), &[huge])
            .await
            .expect_err("payload");
        assert_eq!(err.code, StoreCode::Query);
        assert_eq!(store.count_widgets().await.expect("count"), 0);
    }

    #[tokio::test]
    async fn open_failure_uses_connection_code() {
        let dir = tempfile::tempdir().expect("temp dir");
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"x").expect("blocker");
        let err = open(&OpenConfig::sqlite(
            blocker.join("widgets.db").to_string_lossy().into_owned(),
        ))
        .await
        .expect_err("open");
        assert_eq!(err.code, StoreCode::Connection);
        assert!(err.to_string().starts_with("Connection:"));
        assert!(!err.is_retryable());
    }
}
