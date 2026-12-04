include!("common.rs");
include!("store_map.rs");

/// Server database-backed application stores.
#[derive(Debug, Clone)]
pub struct Stores {
    db: Database,
}

impl Stores {
    /// Creates the application schema, then opens the server storage adapter.
    pub async fn open(url: String) -> Result<Self, StoreOpenError> {
        let db = open_database(&url).await.map_err(open_error)?;
        Ok(Self { db })
    }

    async fn check_connectivity(&self) -> Result<(), OpError> {
        let empty = sc_storage::Filter::new(Vec::new()).map_err(store_query)?;
        sc_storage::Storage::<WidgetRow>::count(&self.db, &empty)
            .await
            .map_err(store_query)?;
        Ok(())
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, OpError> {
        let row = widget_row(name);
        sc_storage::Storage::<WidgetRow>::write(&self.db, &row)
            .await
            .map_err(store_query)?;
        text_row(row)
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, OpError> {
        sc_storage::Storage::<WidgetRow>::read(
            &self.db,
            &[sc_storage::StorageValue::Text(id.to_owned())],
        )
        .await
        .map_err(store_query)?
        .map(text_row)
        .transpose()
    }

    async fn remove_widget_row(&self, id: &str) -> Result<bool, OpError> {
        sc_storage::Storage::<WidgetRow>::delete(
            &self.db,
            &[sc_storage::StorageValue::Text(id.to_owned())],
        )
        .await
        .map_err(store_query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_storage::{Storage, StorageValue};

    #[tokio::test]
    #[ignore = "requires POSTGRES_DATABASE_URL or MYSQL_DATABASE_URL and a real server"]
    async fn generated_storage_round_trips_case_sensitive_widget_keys() {
        let variable = server_database_url();
        let url = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is required"));
        let stores = Stores::open(url).await.expect("open generated store");
        let id = format!("a{}", uuid::Uuid::new_v4());
        let lower = WidgetRow {
            id: StoredWidgetId::from_column(id.clone()),
            name: "lower".into(),
        };
        let upper = WidgetRow {
            id: StoredWidgetId::from_column(id.to_ascii_uppercase()),
            name: "upper".into(),
        };
        stores.db.write(&lower).await.expect("write lower");
        stores.db.write(&upper).await.expect("write upper");
        assert_eq!(
            stores
                .db
                .read(&[StorageValue::Text(lower.id.as_str().into())])
                .await
                .expect("read lower"),
            Some(lower.clone())
        );
        assert_eq!(
            stores
                .db
                .read(&[StorageValue::Text(upper.id.as_str().into())])
                .await
                .expect("read upper"),
            Some(upper.clone())
        );
        Storage::<WidgetRow>::delete(&stores.db, &[StorageValue::Text(lower.id.as_str().into())])
            .await
            .expect("delete lower");
        Storage::<WidgetRow>::delete(&stores.db, &[StorageValue::Text(upper.id.as_str().into())])
            .await
            .expect("delete upper");

        let created = create_widget(
            &stores,
            CreateWidget {
                name: api_types::WidgetName::parse("service-delete").expect("widget name"),
            },
        )
        .await
        .expect("create through service");
        let loaded = get_widget(
            &stores,
            GetWidget {
                id: created.id.clone(),
            },
        )
        .await
        .expect("get through service");
        assert_eq!(loaded, created);
        let deleted = delete_row(&stores, "widgets", created.id.as_str())
            .await
            .expect("delete through service");
        assert_eq!(deleted.id, created.id.as_str());
    }
}
