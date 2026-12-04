//! Schema statements and version changes execute only on the writer connection.
use crate::{SqliteWriterError, batch::Completion, core::storage_error, reply::ReplySlot};
use rusqlite::{Connection, OptionalExtension, Transaction};
use sc_storage::{SchemaSpec, StorageEngine, StorageError, StorageErrorKind, UpgradeStep};

pub(crate) enum Change {
    Create(SchemaSpec),
    Upgrade(String, UpgradeStep),
}
impl Change {
    pub(crate) fn start(&self, connection: &Connection) -> Result<bool, StorageError> {
        let statements = match self {
            Self::Create(spec) => {
                if version(connection, spec.owner())
                    .map_err(schema_error)?
                    .is_some()
                {
                    return Ok(false);
                }
                connection.execute(
                    "CREATE TABLE IF NOT EXISTS schema_versions (owner TEXT PRIMARY KEY, version TEXT NOT NULL)", [],
                ).map_err(|e| schema_error(SqliteWriterError::sqlite(e)))?;
                spec.create_statements(StorageEngine::Sqlite)
            }
            Self::Upgrade(owner, step) => {
                let stored = version(connection, owner).map_err(schema_error)?;
                if stored.as_deref() != Some(step.from_version()) {
                    return Ok(false);
                }
                step.statements(StorageEngine::Sqlite)
            }
        };
        let statements = statements.ok_or_else(|| mismatch("no SQLite statement list"))?;
        for statement in statements {
            connection
                .execute_batch(statement)
                .map_err(|e| schema_error(SqliteWriterError::sqlite(e)))?;
        }
        Ok(true)
    }
    pub(crate) fn finish(&self, connection: &Connection) -> Result<(), StorageError> {
        let changed = match self {
            Self::Create(spec) => connection.execute(
                "INSERT INTO schema_versions (owner, version) VALUES (?1, ?2)",
                [spec.owner(), spec.target_version()],
            ),
            Self::Upgrade(owner, step) => connection.execute(
                "UPDATE schema_versions SET version = ?1 WHERE owner = ?2 AND version = ?3",
                [step.to_version(), owner.as_str(), step.from_version()],
            ),
        }
        .map_err(|e| schema_error(SqliteWriterError::sqlite(e)))?;
        if changed != 1 {
            return Err(mismatch("schema version compare-and-set did not match"));
        }
        Ok(())
    }
}
pub(crate) fn version(
    connection: &Connection,
    owner: &str,
) -> Result<Option<String>, SqliteWriterError> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_versions')",
        [], |row| row.get(0),
    ).map_err(SqliteWriterError::sqlite)?;
    if !exists {
        return Ok(None);
    }
    connection
        .query_row(
            "SELECT version FROM schema_versions WHERE owner = ?1",
            [owner],
            |row| row.get(0),
        )
        .optional()
        .map_err(SqliteWriterError::sqlite)
}

pub(crate) enum Work {
    Version(String, ReplySlot<Option<String>>),
    Apply(Change, ReplySlot<Result<bool, StorageError>>),
}
impl Work {
    pub(crate) fn run(self, transaction: &mut Transaction<'_>) -> Completion {
        match self {
            Self::Version(owner, reply) => reply.completion(version(transaction, &owner)),
            Self::Apply(change, reply) => {
                if reply.is_closed() {
                    return reply.completion(Err(SqliteWriterError::ChannelClosed));
                }
                let result = apply(transaction, &change);
                reply.completion(Ok(result))
            }
        }
    }
    pub(crate) fn fail(self, error: &SqliteWriterError) -> Completion {
        match self {
            Self::Version(_, reply) => reply.completion(Err(error.share())),
            Self::Apply(_, reply) => reply.completion(Err(error.share())),
        }
    }
}
fn apply(transaction: &mut Transaction<'_>, change: &Change) -> Result<bool, StorageError> {
    let savepoint = transaction
        .savepoint()
        .map_err(|e| schema_error(SqliteWriterError::sqlite(e)))?;
    let active = change.start(&savepoint)?;
    if active {
        change.finish(&savepoint)?;
    }
    savepoint
        .commit()
        .map_err(|e| schema_error(SqliteWriterError::commit(e)))?;
    Ok(active)
}
pub(crate) fn schema_error(error: SqliteWriterError) -> StorageError {
    let lock = match &error {
        SqliteWriterError::Sqlite { source, .. } | SqliteWriterError::Commit { source, .. } => {
            source.sqlite_error().is_some_and(|e| {
                matches!(
                    e.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                )
            })
        }
        _ => false,
    };
    if lock {
        StorageError::new(
            StorageErrorKind::Timeout,
            error.code(),
            error.to_string(),
            true,
            error.recovery(),
        )
        .with_source(error)
    } else if matches!(error, SqliteWriterError::DeadlineExceeded) {
        StorageError::new(
            StorageErrorKind::Timeout,
            error.code(),
            error.to_string(),
            false,
            error.recovery(),
        )
    } else {
        storage_error(error)
    }
}
pub(crate) fn mismatch(message: &str) -> StorageError {
    StorageError::new(
        StorageErrorKind::SchemaMismatch,
        "DBSQ.SCHEMA_MISMATCH",
        message,
        false,
        "Supply a schema matching the stored owner version.",
    )
}
