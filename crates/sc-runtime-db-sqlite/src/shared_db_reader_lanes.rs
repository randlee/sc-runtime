//! Reader-lane assembly and defensive connection construction.
//!
//! This is deliberately separate from `shared_db`: the durable writer surface
//! must not grow with reader-lane composition details.

use crate::observability::SqliteObservability;
use crate::reader_pool::{ReaderPool, SharedReadPoolConfig};
use crate::shared_db::{
    SharedDbTarget, TargetLocation, configure_storage_connection, sqlite_error, sqlite_open_error,
};
use crate::writer::{SerialWriterQueue, SqliteWriter};
use rusqlite::{Connection, OpenFlags};
use sc_storage::compat::StorageError;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_IN_MEMORY_DB_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct SharedDb {
    pub(crate) target: Arc<SharedDbTarget>,
    pub(crate) writer_queue: Arc<SerialWriterQueue>,
    pub(crate) transaction_bridge: crate::transaction::Owner,
    pub(crate) writer: Arc<SqliteWriter>,
    pub(crate) read_pool: ReaderPool,
}

impl SharedDb {
    /// Opens native connections and starts the writer/read workers synchronously.
    /// Construction performs blocking SQLite I/O even when the async API is enabled.
    ///
    /// # Errors
    /// Returns a classified storage error if a connection or worker cannot start.
    pub fn open_in_memory_with_observability(
        observability: Arc<dyn SqliteObservability>,
    ) -> Result<Self, StorageError> {
        Self::open_in_memory_with_reader_lanes(observability, SharedReadPoolConfig::default())
    }

    pub(crate) fn open_in_memory_with_reader_lanes(
        observability: Arc<dyn SqliteObservability>,
        reader_lanes: SharedReadPoolConfig,
    ) -> Result<Self, StorageError> {
        let target = Arc::new(SharedDbTarget::memory(format!(
            "file:atm-storage-rusqlite-{}?mode=memory&cache=shared",
            NEXT_IN_MEMORY_DB_ID.fetch_add(1, Ordering::Relaxed)
        )));
        Self::assemble(target, observability, reader_lanes)
    }

    /// Opens a file database and starts its native writer and reader workers.
    /// Construction performs blocking filesystem and SQLite work; the async
    /// feature applies to later storage operations, not this constructor.
    ///
    /// # Errors
    /// Returns a classified storage error if the path, connection or worker setup fails.
    pub fn new(
        path: impl AsRef<Path>,
        observability: Arc<dyn SqliteObservability>,
        reader_lanes: SharedReadPoolConfig,
    ) -> Result<Self, StorageError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                sc_storage::codes::invalid(format!(
                    "failed to create sqlite parent directory {}: {error}",
                    parent.display()
                ))
                .with_source(error)
            })?;
        }
        Self::assemble(
            Arc::new(SharedDbTarget::file(path)),
            observability,
            reader_lanes,
        )
    }

    fn assemble(
        target: Arc<SharedDbTarget>,
        observability: Arc<dyn SqliteObservability>,
        reader_lanes: SharedReadPoolConfig,
    ) -> Result<Self, StorageError> {
        #[cfg(feature = "test-util")]
        let reader_lanes = crate::test_util::readers(reader_lanes);
        reader_lanes.validate()?;
        let writer_queue = Arc::new(SerialWriterQueue::open(target.as_ref())?);
        let writer = Arc::new(SqliteWriter::start_with_queue(
            Arc::clone(&target),
            Arc::clone(&observability),
            Arc::clone(&writer_queue),
        )?);
        let read_pool = ReaderPool::start("shared", Arc::clone(&target), reader_lanes.pool)?;
        tracing::debug!(
            writer_handles = 1,
            path = %target.display(),
            "sqlite boundary assembly opened"
        );
        Ok(Self {
            transaction_bridge: Default::default(),
            writer_queue,
            target,
            writer,
            read_pool,
        })
    }
}

/// Opens a connection which is physically read-only for durable databases and
/// configured defensively for the bounded reader lanes.
pub(crate) fn open_read_connection_for_target(
    target: &SharedDbTarget,
) -> Result<Connection, StorageError> {
    let mut connection = match target.location() {
        TargetLocation::File(path) => Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|error| sqlite_open_error(target, error))?,
        TargetLocation::Memory(uri) => Connection::open_with_flags(
            uri,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|error| sqlite_open_error(target, error))?,
    };
    configure_storage_connection(&mut connection, target)?;
    connection
        .execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA defensive=ON;")
        .map_err(|error| {
            sqlite_error(
                target,
                "failed to configure defensive read-only sqlite connection",
                error,
            )
        })?;
    crate::sql::raw_guard::install_reader(&mut connection).map_err(|error| {
        sqlite_error(
            target,
            "failed to install reader statement authorizer",
            error,
        )
    })?;
    Ok(connection)
}
