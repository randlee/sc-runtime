include!("../common.rs");
include!("../store_map.rs");

use schema::WidgetRow;

{% if ai %}
pub type AiStore = sc_runtime_db_sqlx::{{ db | replace: "postgres", "Postgres" | replace: "mysql", "MySql" }}Store;
{% endif %}

/// {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }}-only stores. There is no adaptor and no SQLite crate.
#[derive(Debug, Clone)]
pub struct Stores {
    {{ db | remove: "sqlite-" }}: store_{{ db | remove: "sqlite-" }}::Store,
}

impl Stores {
    {% if ai %}
    /// Shares the application's selected database with sc-ai.
    pub fn ai_store(&self) -> AiStore {
        self.{{ db }}.storage().clone()
    }
    {% endif %}
    /// Opens the {{ db | remove: "sqlite-" | replace: "mysql", "MySQL" | replace: "postgres", "Postgres" }} database at `url`.
    ///
    /// Constructs `OpenConfig { url }` for this store. `url` is a `{{ db | remove: "sqlite-" }}://`
    /// URL. This function does not join `url` onto a filesystem path.
    ///
    /// # Errors
    ///
    /// Returns `sc_error::Error` when the database cannot be opened.
    pub async fn open(url: String) -> Result<Self, sc_error::Error> {
        let config = schema::OpenConfig::{{ db | remove: "sqlite-" }}(url);
        let {{ db | remove: "sqlite-" }} = store_{{ db | remove: "sqlite-" }}::open(&config).await?;
        Ok(Self { {{ db | remove: "sqlite-" }} })
    }

    async fn check_connectivity(&self) -> Result<(), sc_error::Error> {
        store_{{ db | remove: "sqlite-" }}::probe(&self.{{ db | remove: "sqlite-" }}).await
    }

    async fn insert_widget_row(&self, name: &str) -> Result<RowText, sc_error::Error> {
        let row: WidgetRow = store_{{ db | remove: "sqlite-" }}::insert_widget(&self.{{ db | remove: "sqlite-" }}, name)
            .await
            ?;
        text_row(row)
    }

    async fn fetch_widget_row(&self, id: &str) -> Result<Option<RowText>, sc_error::Error> {
        match store_{{ db | remove: "sqlite-" }}::get_widget(&self.{{ db | remove: "sqlite-" }}, id)
            .await
            ?
        {
            Some(row) => Ok(Some(text_row(row)?)),
            None => Ok(None),
        }
    }

    async fn remove_widget_row(&self, id: &str) -> Result<Remove, sc_error::Error> {
        let removed = store_{{ db | remove: "sqlite-" }}::delete_widget(&self.{{ db | remove: "sqlite-" }}, id)
            .await
            ?;
        Ok(if removed { Remove::Gone } else { Remove::Missing })
    }
}

#[cfg(feature = "scripts")]
impl Stores {
    pub fn script_reader(&self) -> Option<monty_invoke::AsyncHostFn> {
        Some(store_count(self.{{ db | remove: "sqlite-" }}.clone()))
    }
}
