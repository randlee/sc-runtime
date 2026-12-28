use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Observer(Mutex<Vec<SqliteObservabilityEvent>>);
impl SqliteObservability for Observer {
    fn emit(
        &self,
        event: SqliteObservabilityEvent,
    ) -> Result<(), sc_storage::compat::StorageError> {
        self.0.lock().expect("observer").push(event);
        Ok(())
    }
}
pub fn open(path: &std::path::Path) -> SharedDb {
    SharedDb::new(
        path,
        Arc::new(Observer::default()),
        SharedReadPoolConfig::default(),
    )
    .expect("application database")
}
