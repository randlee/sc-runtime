include!("../common.rs");
include!("../store_map.rs");

use std::path::PathBuf;

use schema::WidgetRow;
pub use store_adaptor::apply_sqlite_schema;

/// SQLite plus {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }}. Service depends on the adaptor, not on the store crates.
///
/// Deletion is remote-first without a cross-database transaction. If SQLite
/// fails, its row remains available for a retry; a missing remote row is safe.
#[derive(Debug, Clone)]
pub struct Stores {
    sqlite: store_adaptor::SqliteStore,
    remote: store_adaptor::{{ db | remove: "sqlite-" | replace: "mysql", "Mysql" | replace: "postgres", "Postgres" }}Store,
    flags: store_adaptor::TableFlags,
}

impl Stores {
    /// Shares the application's SQLite database with its scheduler.
    pub fn sqlite_database(&self) -> sc_runtime_db_sqlite::SharedDb {
        self.sqlite.database()
    }

    /// Opens SQLite at `sqlite` and {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} at `remote`.
    ///
    /// `sqlite` is a filesystem path. `remote` is a {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} URL. Each value
    /// becomes its own `OpenConfig { url }`. This function does not read a
    /// `{{ db | remove: "sqlite-" }}://` prefix to choose an engine, and it does not open SQLite
    /// with the remote URL.
    ///
    /// # Errors
    ///
    /// Returns [`StoreOpenError`] when membership rejects `widgets` or either
    /// database cannot be opened.
    pub async fn open(sqlite: PathBuf, remote: String) -> Result<Self, StoreOpenError> {
        let flags = store_adaptor::layout_flags().map_err(membership_error)?;
        flags
            .ensure_shared_table("widgets")
            .map_err(membership_error)?;
        let sqlite = store_adaptor::open_sqlite(&schema::OpenConfig::sqlite(sqlite))
            .await
            .map_err(open_error)?;
        let remote = store_adaptor::open_{{ db | remove: "sqlite-" }}(&schema::OpenConfig::{{ db | remove: "sqlite-" }}(remote))
            .await
            .map_err(open_error)?;
        Ok(Self {
            sqlite,
            remote,
            flags,
        })
    }

    async fn check_connectivity(&self) -> Result<(), OpError> {
        store_adaptor::probe_sqlite(&self.sqlite)
            .await
            .map_err(store_query)?;
        store_adaptor::probe_{{ db | remove: "sqlite-" }}(&self.remote)
            .await
            .map_err(store_query)
    }

    /// Copies the bounded shared widget table to the remote store.
    ///
    /// The application schedules this separately from widget creation. A sync
    /// failure is returned to the scheduler and does not change a local write.
    pub async fn sync_shared_widgets(&self) -> Result<(), OpError> {
        sync_shared_rows(&self.sqlite, &self.remote, &self.flags).await
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        insert_local_widget_row(&self.sqlite, name).await
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        match store_adaptor::get_widget(&self.sqlite, id)
            .await
            .map_err(store_query)?
        {
            Some(row) => Ok(Some(text_row(row)?)),
            None => Ok(None),
        }
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, OpError> {
        let removed = store_adaptor::delete_paired(
            store_adaptor::delete_{{ db | remove: "sqlite-" }}(&self.remote, id),
            store_adaptor::delete_sqlite(&self.sqlite, id),
        )
        .await
        .map_err(store_query)?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}

async fn insert_local_widget_row(
    sqlite: &store_adaptor::SqliteStore,
    name: &str,
) -> Result<RowText, OpError> {
    let row: WidgetRow = store_adaptor::insert_widget(sqlite, name)
        .await
        .map_err(store_query)?;
    text_row(row)
}

async fn sync_shared_rows<S, D>(
    sqlite: &S,
    remote: &D,
    flags: &store_adaptor::TableFlags,
) -> Result<(), OpError>
where
    S: schema::EngineStore,
    D: schema::EngineStore,
{
    store_adaptor::copy_shared_rows(
        sqlite,
        remote,
        &schema::TableName::widgets(),
        flags,
        &store_adaptor::CopyRollup,
    )
    .await
    .map_err(store_query)
}


#[cfg(test)]
mod tests {
    use std::future::Future;

    use schema::{EngineStore, OpenConfig, RowRecord, StoreCode, StoreError, TableName};

    use super::{insert_local_widget_row, sync_shared_rows};

    struct FailingRemote;

    impl EngineStore for FailingRemote {
        fn open(
            _: &OpenConfig,
        ) -> impl Future<Output = Result<Self, StoreError>> + Send {
            async { Ok(Self) }
        }

        fn read_rows(
            &self,
            _: &TableName,
        ) -> impl Future<Output = Result<Vec<RowRecord>, StoreError>> + Send {
            async { Ok(Vec::new()) }
        }

        fn write_rows(
            &self,
            _: &TableName,
            _: &[RowRecord],
        ) -> impl Future<Output = Result<(), StoreError>> + Send {
            async {
                Err(StoreError::new(
                    StoreCode::Unavailable,
                    "controlled remote copy failure",
                ))
            }
        }
    }

    #[tokio::test]
    async fn local_create_succeeds_when_separate_sync_fails() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let sqlite = store_adaptor::open_sqlite(&OpenConfig::sqlite(
            directory.path().join("widgets.db"),
        ))
        .await
        .expect("open local store");
        let created = insert_local_widget_row(&sqlite, "local widget")
            .await
            .expect("local create");
        let flags = store_adaptor::layout_flags().expect("layout flags");
        let error = sync_shared_rows(&sqlite, &FailingRemote, &flags)
            .await
            .expect_err("scheduled sync");

        assert_eq!(error.code.as_str(), "STORE.UNAVAILABLE");
        let stored = store_adaptor::get_widget(&sqlite, created.id.as_str())
            .await
            .expect("read local row");
        assert!(stored.is_some());
    }
}
