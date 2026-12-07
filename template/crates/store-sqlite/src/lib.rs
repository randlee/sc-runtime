//! SQLite widget store backed by the application's shared database.

use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::StorageError;
#[cfg(test)]
use sc_storage::{Reader, StorageErrorKind};
use schema::{EngineStore, RowRecord, StoreTarget, TableName};
#[cfg(test)]
use std::path::PathBuf;
use std::sync::Arc;

#[doc(inline)]
pub use schema::{OpenConfig, StoreCode, StoreError, WidgetId, WidgetRow};

const WIDGETS_SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS widgets (id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL);";

/// Applies the application's tables and any enabled component tables.
pub fn apply_schema(database: &SharedDb, component_tables: &[&str]) -> Result<(), StorageError> {
    database.apply_schema(WIDGETS_SCHEMA)?;
    component_tables
        .iter()
        .try_for_each(|table| database.apply_schema(table))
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

impl EngineStore for Store {
    fn open(
        cfg: &OpenConfig,
    ) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
        Self::connect(cfg)
    }
    async fn read_rows(&self, table: &TableName) -> Result<Vec<RowRecord>, StoreError> {
        schema::read_rows(&self.db, table).await
    }
    async fn write_rows(&self, table: &TableName, rows: &[RowRecord]) -> Result<(), StoreError> {
        schema::write_rows(&self.db, table, rows, |_| Ok(())).await
    }
}

/// Opens the application SQLite database and applies its widget schema.
pub async fn open(config: &OpenConfig) -> Result<Store, StoreError> {
    Store::connect(config).await
}
/// Inserts a widget with a new identifier.
pub async fn insert_widget(store: &Store, name: &str) -> Result<WidgetRow, StoreError> {
    let row = WidgetRow {
        id: WidgetId::from_column(uuid::Uuid::new_v4().simple().to_string()),
        name: name.to_owned(),
    };
    sc_storage::Writer::<WidgetRow>::insert(&store.db, &row)
        .await
        .map_err(StoreError::from)?;
    Ok(row)
}

/// Deletes one widget by its column-text identifier.
pub async fn delete_widget(store: &Store, id: &str) -> Result<bool, StoreError> {
    sc_storage::Writer::<WidgetRow>::delete(
        &store.db,
        &[sc_storage::StorageValue::Text(id.to_owned())],
    )
    .await
    .map_err(StoreError::from)
}

impl Store {
    /// Shares the application database with the scheduler.
    pub fn database(&self) -> SharedDb {
        self.db.clone()
    }
    async fn connect(config: &OpenConfig) -> Result<Self, StoreError> {
        let StoreTarget::SqlitePath(path) = &config.target else {
            return Err(StoreError::new(
                StoreCode::Connection,
                "sqlite OpenConfig must be a filesystem path, not a database URL",
            ));
        };
        let database_path = path.clone();
        let db = tokio::task::spawn_blocking(move || {
            let db = SharedDb::new(
                database_path,
                Arc::new(LogSqlite),
                SharedReadPoolConfig::default(),
            )?;
            apply_schema(&db, &[])?;
            Ok::<_, StorageError>(db)
        })
        .await
        .map_err(|e| StoreError::new(StoreCode::Connection, e.to_string()))?
        .map_err(|e| StoreError::new(StoreCode::Connection, e.to_string()))?;
        Ok(Self {
            db,
            #[cfg(test)]
            path: path.clone(),
        })
    }
    #[cfg(test)]
    async fn count_widgets(&self) -> Result<i64, StoreError> {
        Reader::<WidgetRow>::count(&self.db, &sc_storage::Filter::all())
            .await
            .map(|n| n as i64)
            .map_err(StoreError::from)
    }
    #[cfg(test)]
    async fn journal_mode(&self) -> Result<String, StoreError> {
        let db = rusqlite::Connection::open(&self.path)
            .map_err(|e| StoreError::new(StoreCode::Query, e.to_string()))?;
        db.query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .map_err(|e| StoreError::new(StoreCode::Query, e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    mod contract {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../schema/tests/support/engine_store_contract.rs"
        ));
    }
    use super::*;
    use schema::MAX_PAIRING_ROWS;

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
    async fn engine_store_contract() {
        let dir = tempfile::tempdir().expect("temp dir");
        contract::run::<Store>(&OpenConfig::sqlite(db_url(dir.path()))).await;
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
            schema::get_widget(&store.db, first.id.as_str())
                .await
                .expect("get")
                .is_none()
        );
        assert!(
            schema::get_widget(&store.db, second.id.as_str())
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
                insert_widget(&second, &format!("widget-second-{round}")).await
            };
            let (first, second) = tokio::join!(first_insert, second_insert);
            assert!(!first.expect("first insert").id.is_empty());
            assert!(!second.expect("second insert").id.is_empty());
        }
        assert_eq!(store.count_widgets().await.expect("count"), 100);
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

        let rows = store
            .read_rows(&TableName::widgets())
            .await
            .expect("exact limit");
        assert_eq!(rows.len(), MAX_PAIRING_ROWS);

        connection
            .execute(
                "INSERT INTO widgets (id, name) VALUES (?1, ?2)",
                rusqlite::params!["widget-overflow", "bounded"],
            )
            .expect("seed overflow row");
        let error = store
            .read_rows(&TableName::widgets())
            .await
            .expect_err("limit plus one");
        assert_eq!(error.code, StoreCode::Query);
    }

    #[test]
    fn producer_errors_keep_constraint_and_timeout_classification() {
        for (cause_kind, retryable, expected) in [
            (StorageErrorKind::Constraint, false, StoreCode::Conflict),
            (StorageErrorKind::Timeout, false, StoreCode::Unavailable),
            (StorageErrorKind::Conflict, true, StoreCode::Unavailable),
        ] {
            let cause = StorageError::new(
                cause_kind,
                "TEST.CAUSE",
                "original operation failed",
                retryable,
                "inspect the operation",
            );
            assert_eq!(StoreError::from(cause).code, expected);
        }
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
