// Selected database handle for the AI extension.

/// Store handle selected for AI operations.
pub type AiStore = sc_runtime_db_sqlx::PostgresStore;

/// Returns the selected application database handle for AI operations.
#[must_use]
pub fn ai_store(stores: &service::Stores) -> AiStore {
    stores.selected_database().storage().clone()
}
