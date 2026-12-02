{%- if db == "postgres" or db == "sqlite-postgres" -%}{%- assign engine = "postgres" -%}{%- assign engine_name = "Postgres" -%}{%- assign engine_type = "Postgres" -%}{%- else -%}{%- assign engine = "mysql" -%}{%- assign engine_name = "MySQL" -%}{%- assign engine_type = "Mysql" -%}{%- endif -%}include!("common.rs");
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
{% if engine == "postgres" %}    /// Constructs `OpenConfig { url }` for this store. `url` is a `postgres://`
    /// or `postgresql://` URL. This function does not join `url` onto a
    /// filesystem path.{% else %}    /// Constructs `OpenConfig { url }` for this store. `url` is a `mysql://`
    /// URL. This function does not join `url` onto a filesystem path.{% endif %}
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
{% if engine == "postgres" %}        store_postgres::probe(&self.postgres)
            .await
            .map_err(store_query){% else %}        store_mysql::probe(&self.mysql).await.map_err(store_query){% endif %}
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
        let row = store_{{ engine }}::get_widget(&self.{{ engine }}, id)
            .await
            .map_err(store_query)?;
        if row.is_none() {
            return Ok(Remove::Missing);
        }
        Ok(Remove::Unsupported)
    }
}
