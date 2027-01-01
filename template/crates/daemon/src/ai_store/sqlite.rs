// Selected database handle for the AI extension.

type AiStore = sc_runtime_db_sqlite::SharedDb;

fn ai_store(stores: &service::Stores) -> AiStore {
    stores.selected_database().database()
}
