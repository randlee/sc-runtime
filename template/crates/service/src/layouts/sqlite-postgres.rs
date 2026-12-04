include!("common.rs");
include!("store_map.rs");

use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_runtime_db_sqlx::{PostgresDatabase, PostgresOpenOptions};
use sc_storage::{Storage, StorageValue};
use std::{path::PathBuf, sync::Arc};

#[derive(Debug)]
struct StoreObserver;
impl SqliteObservability for StoreObserver {
    fn emit(&self, _event: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}

/// SQLite rows mirrored to Postgres.
#[derive(Debug, Clone)]
pub struct Stores {
    sqlite: SharedDb,
    remote: PostgresDatabase,
}

impl Stores {
    /// Creates both application schemas, then opens both storage adapters.
    pub async fn open(path: PathBuf, url: String) -> Result<Self, StoreOpenError> {
        store_sqlite::setup(&path).map_err(open_error)?;
        store_postgres::setup(&url).await.map_err(open_error)?;
        let sqlite = SharedDb::new(
            path,
            Arc::new(StoreObserver),
            SharedReadPoolConfig::default(),
        )
        .map_err(open_error)?;
        let remote = PostgresDatabase::open(&url, PostgresOpenOptions::default())
            .await
            .map_err(open_error)?;
        Ok(Self { sqlite, remote })
    }
    async fn check_connectivity(&self) -> Result<(), OpError> {
        let empty = sc_storage::Filter::new(Vec::new()).map_err(store_query)?;
        Storage::<WidgetRow>::count(&self.sqlite, &empty)
            .await
            .map_err(store_query)?;
        Storage::<WidgetRow>::count(&self.remote, &empty)
            .await
            .map_err(store_query)?;
        Ok(())
    }
    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        let row = widget_row(name);
        Storage::<WidgetRow>::write(&self.sqlite, &row)
            .await
            .map_err(store_query)?;
        Storage::<WidgetRow>::write(&self.remote, &row)
            .await
            .map_err(store_query)?;
        text_row(row)
    }
    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        Storage::<WidgetRow>::read(&self.sqlite, &[StorageValue::Text(id.to_owned())])
            .await
            .map_err(store_query)?
            .map(text_row)
            .transpose()
    }
    async fn remove_widget_row(&self, id: &str) -> Result<bool, OpError> {
        Storage::<WidgetRow>::delete(&self.remote, &[StorageValue::Text(id.to_owned())])
            .await
            .map_err(store_query)?;
        Storage::<WidgetRow>::delete(&self.sqlite, &[StorageValue::Text(id.to_owned())])
            .await
            .map_err(store_query)
    }
}
