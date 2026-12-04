//! Futures submit to owned native workers; no native SQLite runs on the caller.
mod schema;
mod submit;
mod transaction;
use crate::{
    SqliteOpenOptions,
    core::{Core, storage_error},
    writer::ops::{ReadKind, ReadOp, WriteOp, count, decode},
};
use sc_storage::{Filter, Order, StorageError, StorageRow, StorageValue};
use std::{num::NonZeroU32, path::Path, sync::Arc};

/// Async handle of one writer and its file readers.
///
/// Dropping the last handle shuts down native workers and may block the current
/// thread for up to [`crate::SHUTDOWN_JOIN`] for the writer and one total reader
/// pool budget. Avoid dropping it on an async runtime worker.
#[derive(Clone)]
pub struct SqliteDatabase {
    pub(crate) core: Arc<Core>,
}
impl SqliteDatabase {
    /// Opens native connections on an owned factory thread.
    ///
    /// # Errors
    /// Returns a typed error for invalid limits, a bad path or native failure.
    pub async fn open(
        path: impl AsRef<Path>,
        options: SqliteOpenOptions,
    ) -> Result<Self, StorageError> {
        let path = path.as_ref().to_owned();
        Self::open_with(move || Core::open(&path, options), || {}, || {}).await
    }
    async fn open_with(
        factory: impl FnOnce() -> Result<Arc<Core>, crate::SqliteWriterError> + Send + 'static,
        published: impl FnOnce() + Send + 'static,
        finished: impl FnOnce() + Send + 'static,
    ) -> Result<Self, StorageError> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let (claimed, claim) = std::sync::mpsc::sync_channel(1);
        let slot = Arc::new(std::sync::Mutex::new(None));
        let factory_slot = Arc::clone(&slot);
        std::thread::Builder::new()
            .name("sqlite-open".into())
            .spawn(move || {
                let result = factory().map(|core| {
                    *factory_slot
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(core);
                });
                let delivered = sender.send(result).is_ok();
                published();
                // Retain native ownership even after readiness was delivered. A
                // caller cancelled before polling readiness must not drop Core on
                // its runtime worker. Claim-channel closure tells us to clean up.
                if delivered {
                    let _ = claim.recv();
                }
                drop(
                    factory_slot
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take(),
                );
                finished();
            })
            .map_err(|e| storage_error(crate::SqliteWriterError::open(e)))?;
        receiver
            .await
            .map_err(|_| storage_error(crate::SqliteWriterError::ChannelClosed))?
            .map_err(storage_error)?;
        let core = slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .ok_or_else(|| storage_error(crate::SqliteWriterError::ChannelClosed))?;
        let _ = claimed.send(());
        Ok(Self { core })
    }
    /// The exact configured limits.
    #[must_use]
    pub fn options(&self) -> &SqliteOpenOptions {
        &self.core.writer.options
    }
    async fn read_op<T: StorageRow>(
        &self,
        kind: ReadKind,
    ) -> Result<crate::writer::ops::ReadOutput, StorageError> {
        submit::read(&self.core, ReadOp::new::<T>(kind)?)
            .await
            .map_err(storage_error)
    }
}
impl<T: StorageRow> sc_storage::Storage<T> for SqliteDatabase {
    async fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError> {
        decode(self.read_op::<T>(ReadKind::Key(key.to_vec())).await?).map(|mut rows| rows.pop())
    }
    async fn read_all(&self) -> Result<Vec<T>, StorageError> {
        decode(self.read_op::<T>(ReadKind::All).await?)
    }
    async fn write(&self, row: &T) -> Result<(), StorageError> {
        submit::write(&self.core.writer, WriteOp::write(row)?)
            .await
            .map_err(storage_error)
            .and_then(crate::writer::ops::written)
    }
    async fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        decode(
            self.read_op::<T>(ReadKind::Where(filter.clone(), order.clone(), limit.get()))
                .await?,
        )
    }
    async fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        count(self.read_op::<T>(ReadKind::Count(filter.clone())).await?)
    }
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        submit::write(&self.core.writer, WriteOp::delete::<T>(key)?)
            .await
            .map(|n| n != 0)
            .map_err(storage_error)
    }
}
#[cfg(test)]
mod tests;
