include!("../common.rs");
include!("../store_map.rs");

use std::path::PathBuf;

use schema::WidgetRow;

/// Membership failures keep the store code and say the file that failed.
fn membership_error(err: schema::StoreError) -> StoreOpenError {
    let mut error = open_error(err);
    error.cause = format!("membership.toml: {}", error.cause);
    error
}

/// SQLite plus {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }}. Service depends on the adaptor, not on the store crates.
///
/// Deletion is remote-first without a cross-database transaction. If SQLite
/// fails, its row remains available for a retry; a missing remote row is safe.
#[derive(Debug, Clone)]
pub struct Stores {
    sqlite: store_adaptor::SqliteStore,
    remote: store_adaptor::{{ db | remove: "sqlite-" | replace: "mysql", "Mysql" | replace: "postgres", "Postgres" }}Store,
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

#[cfg(feature = "scripts")]
impl Stores {
    pub fn script_reader(&self) -> Option<monty_invoke::AsyncHostFn> {
        let store = self.sqlite.clone();
        Some(std::sync::Arc::new(move |_, _| {
            let store = store.clone();
            Box::pin(async move {
                schema::EngineStore::read_rows(&store, &schema::TableName::widgets()).await
                    .map(|rows| serde_json::json!(rows.len()))
                    .map_err(|error| monty_invoke::InvokeError { kind: monty_invoke::ErrorKind::Panicked, message: error.to_string() })
            })
        }))
    }
}
