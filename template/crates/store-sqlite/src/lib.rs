//! SQLite widget store backed by the application's shared database.

use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{Dir, Filter, Query, Reader, StorageValue, Transactional, Tx, Writer};
use schema::{EngineStore, RowRecord, StoreTarget, TableName, check_read_limit, check_write_limit};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
#[cfg(test)]
use std::path::PathBuf;
use std::sync::Arc;

#[doc(inline)]
pub use schema::{OpenConfig, StoreError, WidgetId, WidgetRow};

#[derive(Debug, Clone)]
pub struct Store {
    db: SharedDb,
    #[cfg(test)]
    path: PathBuf,
}

struct LogSqlite;
impl SqliteObservability for LogSqlite {
    fn emit(&self, event: SqliteObservabilityEvent) -> Result<(), sc_error::Error> {
        tracing::warn!(action = event.action, outcome = event.outcome.as_str(), message = %event.message, code = ?event.error_code, "sqlite storage event");
        Ok(())
    }
}

impl EngineStore for Store {
    fn open(
        cfg: &OpenConfig,
    ) -> impl std::future::Future<Output = Result<Self, sc_error::Error>> + Send {
        Self::connect(cfg)
    }
    async fn read_rows(&self, table: &TableName) -> Result<Vec<RowRecord>, sc_error::Error> {
        table.require_widgets()?;
        self.read_widget_rows().await
    }
    async fn write_rows(
        &self,
        table: &TableName,
        rows: &[RowRecord],
    ) -> Result<(), sc_error::Error> {
        table.require_widgets()?;
        check_write_limit(rows)?;
        self.write_widget_rows(rows).await
    }
}

/// Opens the application SQLite database and applies its widget schema.
pub async fn open(config: &OpenConfig) -> Result<Store, sc_error::Error> {
    Store::connect(config).await
}
/// Inserts a widget with a new identifier.
pub async fn insert_widget(store: &Store, name: &str) -> Result<WidgetRow, sc_error::Error> {
    let row = WidgetRow {
        id: WidgetId::from_column(uuid::Uuid::new_v4().simple().to_string()),
        name: name.to_owned(),
    };
    Writer::<WidgetRow>::insert(&store.db, &row).await?;
    Ok(row)
}

/// Reads a widget by identifier.
pub async fn get_widget(
    store: &Store,
    id: impl AsRef<str>,
) -> Result<Option<WidgetRow>, sc_error::Error> {
    Reader::<WidgetRow>::get(&store.db, &[StorageValue::Text(id.as_ref().to_owned())]).await
}

/// Deletes a widget by identifier.
pub async fn delete_widget(store: &Store, id: &str) -> Result<bool, sc_error::Error> {
    Writer::<WidgetRow>::delete(&store.db, &[StorageValue::Text(id.to_owned())]).await
}

/// Checks that the widget table can be queried.
pub async fn probe(store: &Store) -> Result<(), sc_error::Error> {
    Reader::<WidgetRow>::count(&store.db, &Filter::all())
        .await
        .map(|_| ())
}

impl Store {
    /// Shares the application database with the scheduler.
    pub fn database(&self) -> SharedDb {
        self.db.clone()
    }
    async fn connect(config: &OpenConfig) -> Result<Self, sc_error::Error> {
        let StoreTarget::SqlitePath(path) = &config.target else {
            return Err(schema::connection()
                .with_message("sqlite OpenConfig must be a filesystem path, not a database URL"));
        };
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|error| {
                sc_storage::codes::other(format!(
                    "failed to create sqlite parent directory {}: {error}",
                    parent.display()
                ))
                .with_source(error)
            })?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let mut connection = SqliteConnection::connect_with(&options)
            .await
            .map_err(|error| schema::connection().with_message(error.to_string()))?;
        // Use SQLx's direct connection path so the store-open future is Send.
        sqlx::migrate!("./migrations")
            .run_direct(None, &mut connection, false)
            .await
            .map_err(|error| schema::migration().with_message(error.to_string()))?;
        connection
            .close()
            .await
            .map_err(|error| schema::connection().with_message(error.to_string()))?;

        let database_path = path.clone();
        let db = tokio::task::spawn_blocking(move || {
            SharedDb::new(
                database_path,
                Arc::new(LogSqlite),
                SharedReadPoolConfig::default(),
            )
        })
        .await
        .map_err(|error| schema::connection().with_message(error.to_string()))??;
        Ok(Self {
            db,
            #[cfg(test)]
            path: path.clone(),
        })
    }
    async fn read_widget_rows(&self) -> Result<Vec<RowRecord>, sc_error::Error> {
        let query = Query::new(Filter::all())
            .order("id", Dir::Asc)
            .limit(u64::try_from(schema::MAX_PAIRING_ROWS + 1).expect("pairing limit fits u64"));
        let rows = Reader::<WidgetRow>::select(&self.db, &query).await?;
        check_read_limit(&TableName::widgets(), rows.len())?;
        rows.into_iter()
            .map(|row| schema::widget_record_from_columns(row.id.to_string(), row.name))
            .collect()
    }
    async fn write_widget_rows(&self, rows: &[RowRecord]) -> Result<(), sc_error::Error> {
        let widgets = rows
            .iter()
            .map(|row| {
                if row.table != TableName::widgets() {
                    return Err(schema::query()
                        .with_message("row table does not match the destination table"));
                }
                schema::widget_from_payload(&row.payload)
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.db
            .transaction(|tx| {
                let widgets = widgets.clone();
                Box::pin(async move {
                    for widget in &widgets {
                        tx.upsert(widget).await?;
                    }
                    Ok(())
                })
            })
            .await
    }
    #[cfg(test)]
    async fn count_widgets(&self) -> Result<i64, sc_error::Error> {
        Reader::<WidgetRow>::count(&self.db, &sc_storage::Filter::all())
            .await
            .map(|n| n as i64)
    }
    #[cfg(test)]
    async fn journal_mode(&self) -> Result<String, sc_error::Error> {
        let db = rusqlite::Connection::open(&self.path)
            .map_err(|e| schema::query().with_message(e.to_string()))?;
        db.query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .map_err(|e| schema::query().with_message(e.to_string()))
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_inserts_do_not_lock() {
        let _guard = hexide_testing::HangGuard::new();
        let (_dir, store) = empty().await;
        let start = Arc::new(tokio::sync::Barrier::new(101));
        let mut tasks = tokio::task::JoinSet::new();
        for index in 0..100 {
            let store = store.clone();
            let start = Arc::clone(&start);
            tasks.spawn(async move {
                start.wait().await;
                insert_widget(&store, &format!("widget-{index}")).await
            });
        }
        start.wait().await;
        while let Some(result) = tasks.join_next().await {
            assert!(!result.expect("task").expect("insert").id.is_empty());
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
        assert_eq!(
            schema::StoreError::of(&error),
            Some(schema::StoreError::Query {})
        );
    }

    #[test]
    fn storage_error_codes_keep_their_typed_identity() {
        let error = sc_storage::codes::constraint("duplicate widget id");
        assert_eq!(error.code().wire(), "STO.CONSTRAINT");
        assert!(matches!(
            sc_storage::StorageError::of(&error),
            Some(sc_storage::StorageError::Constraint { .. })
        ));
    }

    #[tokio::test]
    async fn open_failure_preserves_storage_classification() {
        let dir = tempfile::tempdir().expect("temp dir");
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"x").expect("blocker");
        let path = blocker.join("widgets.db");
        let cause = SharedDb::new(&path, Arc::new(LogSqlite), SharedReadPoolConfig::default())
            .expect_err("producer rejects blocked parent");
        assert!(matches!(
            sc_storage::StorageError::of(&cause),
            Some(sc_storage::StorageError::Invalid { .. })
        ));
        assert_eq!(cause.code().wire(), "STO.INVALID");
        let err = open(&OpenConfig::sqlite(path.to_string_lossy().into_owned()))
            .await
            .expect_err("open");
        let view = sc_storage::StorageError::of(&err).expect("storage error");
        assert!(matches!(view, sc_storage::StorageError::Other { .. }));
        assert_eq!(err.code(), sc_storage::codes::OTHER);
        let source = std::error::Error::source(&err)
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .unwrap();
        let original = std::error::Error::source(&cause)
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .unwrap();
        assert_eq!(source.kind(), original.kind());
        assert_eq!(source.raw_os_error(), original.raw_os_error());
        assert!(err.message().contains(&blocker.display().to_string()));
        assert!(err.message().contains(&original.to_string()));
        assert_eq!(err.to_string(), err.message());
        assert!(!view.retryable());
    }
}
