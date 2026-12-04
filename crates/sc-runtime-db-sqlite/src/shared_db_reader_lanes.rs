//! Reader-lane assembly and defensive connection construction.
//!
//! This is deliberately separate from `shared_db`: the durable writer surface
//! must not grow with reader-lane composition details.

use crate::AtmError;
#[cfg(test)]
use crate::observability::NullSqliteObservability;
use crate::observability::SqliteObservability;
use crate::reader_pool::{ReaderPool, SharedReadPoolConfig};
#[cfg(test)]
use crate::shared_db::record_opened_connection;
use crate::shared_db::{SharedDbTarget, configure_connection, sqlite_error, sqlite_open_error};
use crate::writer::{SerialWriterQueue, SqliteWriter};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_IN_MEMORY_DB_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct SharedDb {
    #[cfg(feature = "async")]
    pub(crate) transaction_bridge: crate::transaction::Owner,
    pub(crate) target: Arc<SharedDbTarget>,
    pub(crate) writer: Arc<SqliteWriter>,
    pub(crate) writer_queue: Arc<SerialWriterQueue>,
    pub(crate) read_pool: ReaderPool,
    pub(crate) observability: Arc<dyn SqliteObservability>,
}

impl SharedDb {
    pub(crate) fn target(&self) -> &SharedDbTarget {
        self.target.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn open_in_memory_for_test() -> Result<Self, AtmError> {
        Self::open_in_memory_with_reader_lanes(
            Arc::new(NullSqliteObservability),
            SharedReadPoolConfig::default(),
        )
    }

    pub fn open_in_memory_with_observability(
        observability: Arc<dyn SqliteObservability>,
    ) -> Result<Self, sc_storage::StorageError> {
        Self::open_in_memory_with_reader_lanes(observability, SharedReadPoolConfig::default())
            .map_err(crate::error::storage_error)
    }

    pub(crate) fn open_in_memory_with_reader_lanes(
        observability: Arc<dyn SqliteObservability>,
        reader_lanes: SharedReadPoolConfig,
    ) -> Result<Self, AtmError> {
        reader_lanes.validate()?;
        let target = Arc::new(SharedDbTarget::InMemory {
            uri: format!(
                "file:atm-storage-rusqlite-{}?mode=memory&cache=shared",
                NEXT_IN_MEMORY_DB_ID.fetch_add(1, Ordering::Relaxed)
            ),
        });
        Self::assemble(target, observability, reader_lanes)
    }

    #[cfg(test)]
    pub(crate) fn open_with_observability(
        path: impl AsRef<Path>,
        observability: Arc<dyn SqliteObservability>,
    ) -> Result<Self, AtmError> {
        Self::new_inner(path, observability, SharedReadPoolConfig::default())
    }

    pub fn new(
        path: impl AsRef<Path>,
        observability: Arc<dyn SqliteObservability>,
        reader_lanes: SharedReadPoolConfig,
    ) -> Result<Self, sc_storage::StorageError> {
        Self::new_inner(path, observability, reader_lanes).map_err(crate::error::storage_error)
    }

    fn new_inner(
        path: impl AsRef<Path>,
        observability: Arc<dyn SqliteObservability>,
        reader_lanes: SharedReadPoolConfig,
    ) -> Result<Self, AtmError> {
        reader_lanes.validate()?;
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                AtmError::mailbox_write(format!(
                    "failed to create sqlite parent directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        Self::assemble(
            Arc::new(SharedDbTarget::Path(path)),
            observability,
            reader_lanes,
        )
    }

    fn assemble(
        target: Arc<SharedDbTarget>,
        observability: Arc<dyn SqliteObservability>,
        reader_lanes: SharedReadPoolConfig,
    ) -> Result<Self, AtmError> {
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
            #[cfg(feature = "async")]
            transaction_bridge: Default::default(),
            target,
            writer,
            writer_queue,
            read_pool,
            observability,
        })
    }
}

/// Opens a connection which is physically read-only for durable databases and
/// configured defensively for the bounded reader lanes.
pub(crate) fn open_read_connection_for_target(
    target: &SharedDbTarget,
) -> Result<Connection, AtmError> {
    let mut connection = match target {
        SharedDbTarget::Path(path) => Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|error| sqlite_open_error(target, error))?,
        SharedDbTarget::InMemory { uri } => Connection::open_with_flags(
            uri,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|error| sqlite_open_error(target, error))?,
    };
    configure_connection(&mut connection, target)?;
    connection
        .execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA defensive=ON;")
        .map_err(|error| {
            sqlite_error(
                target,
                "failed to configure defensive read-only sqlite connection",
                error,
            )
        })?;
    #[cfg(test)]
    record_opened_connection(target);
    Ok(connection)
}
