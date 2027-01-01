include!("../common.rs");
include!("../store_map.rs");

use std::path::PathBuf;

use schema::WidgetRow;

{% if ai %}
pub type AiStore = sc_runtime_db_sqlite::SharedDb;
{% endif %}

/// SQLite-only stores. There is no adaptor.
#[derive(Debug, Clone)]
pub struct Stores {
    sqlite: store_sqlite::Store,
}

impl Stores {
    {% if ai %}
    /// Shares the application's selected database with sc-ai.
    pub fn ai_store(&self) -> AiStore {
        self.sqlite.database()
    }
    {% endif %}
    /// Shares the application's SQLite database with its scheduler.
    pub fn sqlite_database(&self) -> sc_runtime_db_sqlite::SharedDb {
        self.sqlite.database()
    }

    /// Opens the SQLite file at `path`.
    ///
    /// Constructs `OpenConfig { url }` for this store. `url` is that filesystem
    /// path. A relative path is already joined to the instance root by the daemon.
    ///
    /// # Errors
    ///
    /// Returns `sc_error::Error` when the database cannot be opened.
    pub async fn open(path: PathBuf) -> Result<Self, sc_error::Error> {
        let config = schema::OpenConfig::sqlite(path);
        let sqlite = store_sqlite::open(&config).await?;
        Ok(Self { sqlite })
    }

    async fn check_connectivity(&self) -> Result<(), sc_error::Error> {
        store_sqlite::probe(&self.sqlite).await
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, sc_error::Error> {
        let row: WidgetRow = store_sqlite::insert_widget(&self.sqlite, name)
            .await
            ?;
        text_row(row)
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, sc_error::Error> {
        match store_sqlite::get_widget(&self.sqlite, id)
            .await
            ?
        {
            Some(row) => Ok(Some(text_row(row)?)),
            None => Ok(None),
        }
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, sc_error::Error> {
        let removed = store_sqlite::delete_widget(&self.sqlite, id)
            .await
            ?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}

#[cfg(feature = "scripts")]
impl Stores {
    pub fn script_reader(&self) -> Option<monty_invoke::AsyncHostFn> {
        Some(store_count(self.sqlite.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn delete_row_removes_widget_and_reports_missing() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let stores = Stores::open(directory.path().join("{{project-name}}.db")).await.expect("open");
        let widget = create_widget(&stores, CreateWidget { name: WidgetName::parse("one").unwrap() })
            .await.expect("create");
        let id = widget.id.as_str();
        let deleted = delete_row(&stores, "widgets", id).await.expect("delete");
        assert_eq!(deleted.table, "widgets");
        assert_eq!(deleted.id, id);
        let error = delete_row(&stores, "widgets", id).await.expect_err("missing");
        assert_eq!(error.code().wire(), "ROW.NOT_FOUND");
        let error = get_widget(&stores, GetWidget { id: widget.id }).await.expect_err("missing widget");
        assert_eq!(error.code().wire(), "WIDGET.NOT_FOUND");
        let second = create_widget(&stores, CreateWidget { name: WidgetName::parse("two").unwrap() })
            .await.expect("create second");
        let second_id = second.id.clone();
        let deleted = delete_widget(&stores, DeleteWidget { id: second.id }).await.expect("delete widget");
        assert_eq!(deleted.id, second_id.as_str());
        let error = get_widget(&stores, GetWidget { id: second_id }).await.expect_err("missing second widget");
        assert_eq!(error.code().wire(), "WIDGET.NOT_FOUND");
    }
}
