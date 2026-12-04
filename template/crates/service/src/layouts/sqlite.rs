include!("common.rs");
include!("store_map.rs");

use std::{path::PathBuf, sync::Arc};

use sc_runtime_db_sqlite::{SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent};

#[derive(Debug)]
struct StoreObserver;

impl SqliteObservability for StoreObserver {
    fn emit(&self, _event: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}

/// SQLite-backed application stores.
#[derive(Debug, Clone)]
pub struct Stores {
    db: SharedDb,
}

impl Stores {
    /// Creates the application schema, then opens the SQLite storage adapter.
    pub async fn open(path: PathBuf) -> Result<Self, StoreOpenError> {
        store_sqlite::setup(&path).map_err(open_error)?;
        let db = SharedDb::new(path, Arc::new(StoreObserver), SharedReadPoolConfig::default())
            .map_err(open_error)?;
        Ok(Self { db })
    }

    async fn check_connectivity(&self) -> Result<(), OpError> {
        self.db.check_widget_storage().await.map_err(store_query)
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        let row = widget_row(name);
        self.db.put_widget(&row).await.map_err(store_query)?;
        text_row(row)
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        self.db
            .get_widget(id)
            .await
            .map_err(store_query)?
            .map(text_row)
            .transpose()
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, OpError> {
        Ok(if self.db.delete_widget(id).await.map_err(store_query)? {
            Remove::Gone
        } else {
            Remove::Missing
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_storage::{Storage, StorageValue};

    #[tokio::test]
    async fn repeatable_setup_and_storage_keep_case_sensitive_widget_identity() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("widgets.db");
        store_sqlite::setup(&path).expect("first setup");
        store_sqlite::setup(&path).expect("repeat setup");
        let stores = Stores::open(path).await.expect("open");
        let lower = WidgetRow {
            id: StoredWidgetId::from_column("abc"),
            name: "lower".to_owned(),
        };
        let upper = WidgetRow {
            id: StoredWidgetId::from_column("ABC"),
            name: "upper".to_owned(),
        };
        stores.db.write(&lower).await.expect("write lower");
        stores.db.write(&upper).await.expect("write upper");
        assert_eq!(
            stores.db.read(&[StorageValue::Text("abc".to_owned())]).await.expect("read lower"),
            Some(lower)
        );
        assert_eq!(
            stores.db.read(&[StorageValue::Text("ABC".to_owned())]).await.expect("read upper"),
            Some(upper)
        );
    }
}
