use super::submit;
use crate::{
    SqliteOpenOptions,
    core::{Core, storage_error},
    writer::ops::{ReadKind, ReadOp, WriteOp, count, decode},
};
use sc_storage::{Filter, Order, StorageError, StorageRow, StorageValue};
use std::{num::NonZeroU32, path::Path, sync::Arc};

/// Native blocking view of one writer and its file readers.
#[derive(Clone)]
pub struct SqliteDatabase {
    pub(crate) core: Arc<Core>,
}
impl SqliteDatabase {
    /// Opens the writer and read-only pool, applying the SQLite open policy.
    ///
    /// # Errors
    /// Returns a typed open error for invalid limits, a bad path or native failure.
    pub fn open(path: impl AsRef<Path>, options: SqliteOpenOptions) -> Result<Self, StorageError> {
        Core::open(path.as_ref(), options)
            .map(|core| Self { core })
            .map_err(storage_error)
    }
    /// The exact limits of this database.
    #[must_use]
    pub fn options(&self) -> &SqliteOpenOptions {
        &self.core.writer.options
    }
    /// Returns a raw view of this database's existing single writer.
    pub fn writer(&self) -> super::SqliteWriter {
        super::SqliteWriter::from_shared(Arc::clone(&self.core.writer))
    }
    fn read_op<T: StorageRow>(
        &self,
        kind: ReadKind,
    ) -> Result<crate::writer::ops::ReadOutput, StorageError> {
        let op = ReadOp::new::<T>(kind)?;
        submit::read(&self.core, op).map_err(storage_error)
    }
}
impl<T: StorageRow> sc_storage::blocking::BlockingStorage<T> for SqliteDatabase {
    fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError> {
        decode(self.read_op::<T>(ReadKind::Key(key.to_vec()))?).map(|mut rows| rows.pop())
    }
    fn read_all(&self) -> Result<Vec<T>, StorageError> {
        decode(self.read_op::<T>(ReadKind::All)?)
    }
    fn write(&self, row: &T) -> Result<(), StorageError> {
        submit::write(&self.core.writer, WriteOp::write(row)?)
            .map_err(storage_error)
            .and_then(crate::writer::ops::written)
    }
    fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        decode(self.read_op::<T>(ReadKind::Where(filter.clone(), order.clone(), limit.get()))?)
    }
    fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        count(self.read_op::<T>(ReadKind::Count(filter.clone()))?)
    }
    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        submit::write(&self.core.writer, WriteOp::delete::<T>(key)?)
            .map(|n| n != 0)
            .map_err(storage_error)
    }
}
