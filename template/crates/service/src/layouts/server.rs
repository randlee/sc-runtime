include!("common.rs");
include!("store_map.rs");

{% if db == "postgres" %}
use sc_runtime_db_sqlx::{PostgresDatabase, PostgresOpenOptions};
type Database = PostgresDatabase;
{% else %}
use sc_runtime_db_sqlx::{MySqlDatabase, MySqlOpenOptions};
type Database = MySqlDatabase;
{% endif %}

/// Server database-backed application stores.
#[derive(Debug, Clone)]
pub struct Stores {
    db: Database,
}

impl Stores {
    /// Creates the application schema, then opens the server storage adapter.
    pub async fn open(url: String) -> Result<Self, StoreOpenError> {
        {% if db == "postgres" %}
        store_postgres::setup(&url).await.map_err(open_error)?;
        let db = PostgresDatabase::open(&url, PostgresOpenOptions::default())
            .await
            .map_err(open_error)?;
        {% else %}
        store_mysql::setup(&url).await.map_err(open_error)?;
        let db = MySqlDatabase::open(&url, MySqlOpenOptions::default())
            .await
            .map_err(open_error)?;
        {% endif %}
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
    async fn generated_storage_round_trips_case_sensitive_widget_keys() {
        {% if db == "postgres" %}
        let variable = "POSTGRES_DATABASE_URL";
        {% else %}
        let variable = "MYSQL_DATABASE_URL";
        {% endif %}
        let Ok(url) = std::env::var(variable) else {
            assert_ne!(std::env::var("REQUIRE_SERVER_DATABASE").as_deref(), Ok("1"), "{variable} is required");
            return;
        };
        let stores = Stores::open(url).await.expect("open generated store");
        let id = format!("a{}", uuid::Uuid::new_v4());
        let lower = WidgetRow { id: StoredWidgetId::from_column(id.clone()), name: "lower".into() };
        let upper = WidgetRow { id: StoredWidgetId::from_column(id.to_ascii_uppercase()), name: "upper".into() };
        stores.db.write(&lower).await.expect("write lower");
        stores.db.write(&upper).await.expect("write upper");
        assert_eq!(stores.db.read(&[StorageValue::Text(lower.id.as_str().into())]).await.expect("read lower"), Some(lower.clone()));
        assert_eq!(stores.db.read(&[StorageValue::Text(upper.id.as_str().into())]).await.expect("read upper"), Some(upper.clone()));
        Storage::<WidgetRow>::delete(&stores.db, &[StorageValue::Text(lower.id.as_str().into())]).await.expect("delete lower");
        Storage::<WidgetRow>::delete(&stores.db, &[StorageValue::Text(upper.id.as_str().into())]).await.expect("delete upper");
    }
}
