//! SQLite adapter health probe.

use crate::shared_db::{SharedDb, SharedDbTarget, open_connection_for_target, sqlite_error};
use crate::shared_db_reader_lanes::open_read_connection_for_target;
use std::sync::Arc;

impl SharedDb {
    /// Checks that the writer is alive and that the database can be read and written.
    ///
    /// The write probe opens an immediate transaction and rolls it back without
    /// changing application data.
    pub async fn health_check(&self) -> Result<(), sc_error::Error> {
        let target = Arc::clone(&self.target);
        let writer_alive = self.writer.is_alive();
        tokio::task::spawn_blocking(move || {
            Self::health_with(
                writer_alive,
                || check_readable(target.as_ref()),
                || check_writable(target.as_ref()),
            )
        })
        .await
        .map_err(|error| {
            sc_storage::codes::store_unavailable(format!(
                "SQLite health probe task failed: {error}"
            ))
        })?
    }

    fn health_with(
        writer_alive: bool,
        readable: impl FnOnce() -> Result<(), sc_error::Error>,
        writable: impl FnOnce() -> Result<(), sc_error::Error>,
    ) -> Result<(), sc_error::Error> {
        if !writer_alive {
            return Err(sc_storage::codes::store_unavailable(
                "SQLite writer thread is not alive",
            ));
        }
        readable().map_err(|error| {
            sc_storage::codes::store_unavailable(format!(
                "SQLite database file is not readable: {error}"
            ))
            .with_source(error)
        })?;
        writable().map_err(|error| {
            sc_storage::codes::store_unavailable(format!(
                "SQLite database file is not writable: {error}"
            ))
            .with_source(error)
        })
    }
}

fn check_readable(target: &SharedDbTarget) -> Result<(), sc_error::Error> {
    let connection = open_read_connection_for_target(target)?;
    connection
        .query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0))
        .map(|_| ())
        .map_err(|error| sqlite_error(target, "failed to read sqlite schema version", error))
}

fn check_writable(target: &SharedDbTarget) -> Result<(), sc_error::Error> {
    let connection = open_connection_for_target(target)?;
    connection
        .execute_batch("BEGIN IMMEDIATE; ROLLBACK;")
        .map_err(|error| sqlite_error(target, "failed to acquire sqlite write access", error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::NullSqliteObservability;
    use crate::reader_pool::SharedReadPoolConfig;
    use std::sync::Arc;

    #[test]
    fn health_reports_writer_failure_without_calling_file_probes() {
        let result = SharedDb::health_with(
            false,
            || panic!("read probe runs only after a live writer"),
            || panic!("write probe runs only after a live writer"),
        );
        let error = result.unwrap_err();
        assert_eq!(error.code(), sc_storage::codes::STORE_UNAVAILABLE);
        assert!(error.to_string().contains("writer thread is not alive"));
    }

    #[test]
    fn health_reports_unreadable_database_file() {
        let read_error = sc_storage::codes::store_unavailable("controlled read failure");
        let read_result = SharedDb::health_with(
            true,
            || Err(read_error),
            || panic!("write probe runs only after a successful read probe"),
        );
        let read_error = read_result.unwrap_err();
        assert_eq!(read_error.code(), sc_storage::codes::STORE_UNAVAILABLE);
        assert!(read_error.to_string().contains("not readable"));
    }

    #[test]
    fn health_reports_unwritable_database_file() {
        let write_error = sc_storage::codes::store_unavailable("controlled write failure");
        let write_result = SharedDb::health_with(true, || Ok(()), || Err(write_error));
        let write_error = write_result.unwrap_err();
        assert_eq!(write_error.code(), sc_storage::codes::STORE_UNAVAILABLE);
        assert!(write_error.to_string().contains("not writable"));
    }

    #[test]
    fn health_check_checks_a_live_file_database_without_mutating_it() {
        let file = tempfile::NamedTempFile::new().expect("create sqlite file");
        let database = SharedDb::new(
            file.path(),
            Arc::new(NullSqliteObservability),
            SharedReadPoolConfig::default(),
        )
        .expect("open file database");
        database
            .apply_schema(
                "CREATE TABLE health_probe (value INTEGER NOT NULL); \
                 INSERT INTO health_probe (value) VALUES (7);",
            )
            .expect("create a health probe fixture");
        let target = Arc::clone(&database.target);
        let stored_value = || {
            open_read_connection_for_target(target.as_ref())
                .expect("open a read connection")
                .query_row("SELECT value FROM health_probe", [], |row| {
                    row.get::<_, i64>(0)
                })
                .expect("read the fixture value")
        };

        assert_eq!(stored_value(), 7);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build test runtime")
            .block_on(database.health_check())
            .expect("all health checks pass");
        assert_eq!(stored_value(), 7, "health check must not mutate data");
    }
}
