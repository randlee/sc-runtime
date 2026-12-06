//! Consumer-owned SQLite database with the blocking cron adapter.
use sc_cron::{BlockingCronStorage, CronError, ScheduleLimits, StoreError, StoreErrorKind};
use std::path::Path;
use std::sync::Arc;

struct Observer;
impl sc_runtime_db_sqlite::SqliteObservability for Observer {
    fn emit(
        &self,
        _: sc_runtime_db_sqlite::SqliteObservabilityEvent,
    ) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}

/// Opens an application-owned SQLite database and its blocking cron adapter.
pub fn open_store(path: &Path) -> Result<BlockingCronStorage, CronError> {
    rusqlite::Connection::open(path)
        .map_err(application_error)?
        .execute_batch(sc_cron::SQLITE_SCHEMA)
        .map_err(application_error)?;
    let db = sc_runtime_db_sqlite::SharedDb::new(path, Arc::new(Observer), Default::default())
        .map_err(|error| {
            StoreError::new(StoreErrorKind::Other, "application_database_failed").with_source(error)
        })?;
    Ok(BlockingCronStorage::new(db, ScheduleLimits::default()))
}

fn application_error(error: rusqlite::Error) -> CronError {
    StoreError::new(StoreErrorKind::Other, "application_database_failed")
        .with_source(error)
        .into()
}
