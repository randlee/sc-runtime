include!("../common.rs");
include!("../store_map.rs");

use std::path::PathBuf;

use schema::WidgetRow;

{% if ai %}
pub type AiStore = sc_runtime_db_sqlx::{{ db | remove: "sqlite-" | replace: "postgres", "Postgres" | replace: "mysql", "MySql" }}Store;
{% endif %}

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
    {% if ai %}
    /// Shares the application's selected remote database with sc-ai.
    pub fn ai_store(&self) -> AiStore {
        self.remote.storage().clone()
    }
    {% endif %}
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
    /// Returns `sc_error::Error` when membership rejects `widgets` or either
    /// database cannot be opened.
    pub async fn open(sqlite: PathBuf, remote: String) -> Result<Self, sc_error::Error> {
        let flags = store_adaptor::layout_flags()?;
        flags
            .ensure_shared_table("widgets")
            ?;
        let sqlite = store_adaptor::open_sqlite(&schema::OpenConfig::sqlite(sqlite))
            .await
            ?;
        let remote = store_adaptor::open_{{ db | remove: "sqlite-" }}(&schema::OpenConfig::{{ db | remove: "sqlite-" }}(remote))
            .await
            ?;
        Ok(Self {
            sqlite,
            remote,
        })
    }

    async fn check_connectivity(&self) -> Result<(), sc_error::Error> {
        store_adaptor::probe_sqlite(&self.sqlite)
            .await
            ?;
        store_adaptor::probe_{{ db | remove: "sqlite-" }}(&self.remote)
            .await
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, sc_error::Error> {
        insert_local_widget_row(&self.sqlite, name).await
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, sc_error::Error> {
        match store_adaptor::get_widget(&self.sqlite, id)
            .await
            ?
        {
            Some(row) => Ok(Some(text_row(row)?)),
            None => Ok(None),
        }
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, sc_error::Error> {
        let removed = store_adaptor::delete_paired(
            store_adaptor::delete_{{ db | remove: "sqlite-" }}(&self.remote, id),
            store_adaptor::delete_sqlite(&self.sqlite, id),
        )
        .await
        ?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}

async fn insert_local_widget_row(
    sqlite: &store_adaptor::SqliteStore,
    name: &str,
) -> Result<RowText, sc_error::Error> {
    let row: WidgetRow = store_adaptor::insert_widget(sqlite, name)
        .await
        ?;
    text_row(row)
}

#[cfg(feature = "scripts")]
impl Stores {
    pub fn script_reader(&self) -> Option<monty_invoke::AsyncHostFn> {
        Some(store_count(self.sqlite.clone()))
    }
}
