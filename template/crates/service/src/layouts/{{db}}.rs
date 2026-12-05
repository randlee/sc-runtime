{% assign engine = db | remove: "sqlite-" %}
{% if engine == "mysql" %}{% assign engine_name = "MySQL" %}{% assign engine_type = "Mysql" %}{% else %}{% assign engine_name = "Postgres" %}{% assign engine_type = "Postgres" %}{% endif %}
{% if db == "none" %}
include!("common.rs");

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// In-memory rows. The mutex is `std::sync::Mutex` because the guard is never
/// held across `.await`: each method locks, updates the map, and drops the
/// guard before it returns. A multi-thread Tokio runtime may clone `Stores`
/// and call it from several tasks. Those tasks do not need `tokio::sync::Mutex`.
#[derive(Debug)]
struct Memory {
    /// Next id. Delete does not decrease this counter, so an id is not reused.
    next_id: u64,
    rows: HashMap<String, String>,
}

/// No database. Widget rows live in memory for the process.
#[derive(Clone, Debug)]
pub struct Stores {
    rows: Arc<Mutex<Memory>>,
}

impl Stores {
    /// Opens an empty in-memory store.
    ///
    /// This layout has no database, so opening cannot fail. The return type
    /// is `Self`, not a `Result`.
    pub async fn open() -> Self {
        Self {
            rows: Arc::new(Mutex::new(Memory {
                next_id: 0,
                rows: HashMap::new(),
            })),
        }
    }

    async fn check_connectivity(&self) -> Result<(), OpError> {
        let _ = self;
        Ok(())
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        let mut rows = self.rows.lock().unwrap_or_else(|err| err.into_inner());
        rows.next_id = rows.next_id.saturating_add(1);
        let raw = format!("{:032x}", rows.next_id);
        let id = WidgetId::parse(&raw).map_err(|_| {
            widget_error(
                ErrorKind::Internal,
                "STORE.QUERY",
                "the stored id is not a widget id",
                STORE_RECOVERY,
            )
        })?;
        let stored_name = WidgetName::parse(name).map_err(|_| {
            widget_error(
                ErrorKind::Internal,
                "STORE.QUERY",
                "the stored name is longer than the widget name limit",
                STORE_RECOVERY,
            )
        })?;
        rows.rows.insert(raw, stored_name.as_str().to_owned());
        drop(rows);
        Ok(RowText {
            id,
            name: stored_name,
        })
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        let rows = self.rows.lock().unwrap_or_else(|err| err.into_inner());
        let Some(name) = rows.rows.get(id) else {
            return Ok(None);
        };
        let id = WidgetId::parse(id).map_err(|_| {
            widget_error(
                ErrorKind::Internal,
                "STORE.QUERY",
                "the stored id is not a widget id",
                STORE_RECOVERY,
            )
        })?;
        let name = WidgetName::parse(name).map_err(|_| {
            widget_error(
                ErrorKind::Internal,
                "STORE.QUERY",
                "the stored name is longer than the widget name limit",
                STORE_RECOVERY,
            )
        })?;
        Ok(Some(RowText { id, name }))
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, OpError> {
        let mut rows = self.rows.lock().unwrap_or_else(|err| err.into_inner());
        if rows.rows.remove(id).is_none() {
            return Ok(Remove::Missing);
        }
        Ok(Remove::Gone)
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn delete_does_not_reuse_widget_ids() {
        let stores = super::Stores::open().await;
        let first = stores.insert_widget_row("one").await.expect("one");
        let second = stores.insert_widget_row("two").await.expect("two");
        stores
            .remove_widget_row(first.id.as_str())
            .await
            .expect("delete");
        let third = stores.insert_widget_row("three").await.expect("three");
        assert_ne!(third.id, first.id);
        assert_ne!(third.id, second.id);
        let still = stores
            .fetch_widget_row(second.id.as_str())
            .await
            .expect("fetch");
        assert!(still.is_some());
    }
}
{% elsif db == "sqlite" %}
include!("common.rs");
include!("store_map.rs");

use std::path::PathBuf;

use schema::WidgetRow;

/// SQLite-only stores. There is no adaptor.
#[derive(Debug, Clone)]
pub struct Stores {
    sqlite: store_sqlite::Store,
}

impl Stores {
    /// Opens the SQLite file at `path`.
    ///
    /// Constructs `OpenConfig { url }` for this store. `url` is that filesystem
    /// path. A relative path is already joined to the instance root by the daemon.
    ///
    /// # Errors
    ///
    /// Returns [`StoreOpenError`] when the database cannot be opened.
    pub async fn open(path: PathBuf) -> Result<Self, StoreOpenError> {
        let config = schema::OpenConfig::sqlite(path);
        let sqlite = store_sqlite::open(&config).await.map_err(open_error)?;
        Ok(Self { sqlite })
    }

    async fn check_connectivity(&self) -> Result<(), OpError> {
        store_sqlite::probe(&self.sqlite).await.map_err(store_query)
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        let row: WidgetRow = store_sqlite::insert_widget(&self.sqlite, name)
            .await
            .map_err(store_query)?;
        text_row(row)
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        match store_sqlite::get_widget(&self.sqlite, id)
            .await
            .map_err(store_query)?
        {
            Some(row) => Ok(Some(text_row(row)?)),
            None => Ok(None),
        }
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, OpError> {
        let removed = store_sqlite::delete_widget(&self.sqlite, id)
            .await
            .map_err(store_query)?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn delete_row_removes_widget_and_reports_missing() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let stores = Stores::open(directory.path().join("widgets.db")).await.expect("open");
        let widget = create_widget(&stores, CreateWidget { name: WidgetName::parse("one").unwrap() })
            .await.expect("create");
        let id = widget.id.as_str();
        let deleted = delete_row(&stores, "widgets", id).await.expect("delete");
        assert_eq!(deleted.table, "widgets");
        assert_eq!(deleted.id, id);
        let error = delete_row(&stores, "widgets", id).await.expect_err("missing");
        assert_eq!(error.code.as_str(), "ROW.NOT_FOUND");
        let error = get_widget(&stores, GetWidget { id: widget.id }).await.expect_err("missing widget");
        assert_eq!(error.code.as_str(), "WIDGET.NOT_FOUND");
        let second = create_widget(&stores, CreateWidget { name: WidgetName::parse("two").unwrap() })
            .await.expect("create second");
        let second_id = second.id.clone();
        let deleted = delete_widget(&stores, DeleteWidget { id: second.id }).await.expect("delete widget");
        assert_eq!(deleted.id, second_id.as_str());
        let error = get_widget(&stores, GetWidget { id: second_id }).await.expect_err("missing second widget");
        assert_eq!(error.code.as_str(), "WIDGET.NOT_FOUND");
    }
}
{% elsif db == "mysql" or db == "postgres" %}
include!("common.rs");
include!("store_map.rs");

use schema::WidgetRow;

/// {{ engine_name }}-only stores. There is no adaptor and no SQLite crate.
#[derive(Debug, Clone)]
pub struct Stores {
    {{ engine }}: store_{{ engine }}::Store,
}

impl Stores {
    /// Opens the {{ engine_name }} database at `url`.
    ///
    /// Constructs `OpenConfig { url }` for this store. `url` is a `{{ engine }}://`
{% if db == "postgres" %}
    /// or `postgresql://` URL. This function does not join `url` onto a
    /// filesystem path.
{% else %}
    /// URL. This function does not join `url` onto a filesystem path.
{% endif %}
    ///
    /// # Errors
    ///
    /// Returns [`StoreOpenError`] when the database cannot be opened.
    pub async fn open(url: String) -> Result<Self, StoreOpenError> {
        let config = schema::OpenConfig::{{ engine }}(url);
        let {{ engine }} = store_{{ engine }}::open(&config).await.map_err(open_error)?;
        Ok(Self { {{ engine }} })
    }

    async fn check_connectivity(&self) -> Result<(), OpError> {
        store_{{ engine }}::probe(&self.{{ engine }}).await.map_err(store_query)
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        let row: WidgetRow = store_{{ engine }}::insert_widget(&self.{{ engine }}, name)
            .await
            .map_err(store_query)?;
        text_row(row)
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        match store_{{ engine }}::get_widget(&self.{{ engine }}, id)
            .await
            .map_err(store_query)?
        {
            Some(row) => Ok(Some(text_row(row)?)),
            None => Ok(None),
        }
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, OpError> {
        let removed = store_{{ engine }}::delete_widget(&self.{{ engine }}, id)
            .await
            .map_err(store_query)?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}
{% else %}
include!("common.rs");
include!("store_map.rs");

use std::path::PathBuf;

use schema::WidgetRow;

/// SQLite plus {{ engine_name }}. Service depends on the adaptor, not on the store crates.
///
/// Deletion is remote-first without a cross-database transaction. If SQLite
/// fails, its row remains available for a retry; a missing remote row is safe.
#[derive(Debug, Clone)]
pub struct Stores {
    sqlite: store_adaptor::SqliteStore,
    remote: store_adaptor::{{ engine_type }}Store,
    flags: store_adaptor::TableFlags,
}

impl Stores {
    /// Opens SQLite at `sqlite` and {{ engine_name }} at `remote`.
    ///
    /// `sqlite` is a filesystem path. `remote` is a {{ engine_name }} URL. Each value
    /// becomes its own `OpenConfig { url }`. This function does not read a
    /// `{{ engine }}://` prefix to choose an engine, and it does not open SQLite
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
        let remote = store_adaptor::open_{{ engine }}(&schema::OpenConfig::{{ engine }}(remote))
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
        store_adaptor::probe_{{ engine }}(&self.remote)
            .await
            .map_err(store_query)
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        let row: WidgetRow = store_adaptor::insert_widget(&self.sqlite, name)
            .await
            .map_err(store_query)?;
        store_adaptor::copy_shared_rows(
            &self.sqlite,
            &self.remote,
            &schema::TableName::widgets(),
            &self.flags,
            &store_adaptor::CopyRollup,
        )
        .await
        .map_err(store_query)?;
        text_row(row)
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
            store_adaptor::delete_{{ engine }}(&self.remote, id),
            store_adaptor::delete_sqlite(&self.sqlite, id),
        )
        .await
        .map_err(store_query)?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}
{% endif %}
